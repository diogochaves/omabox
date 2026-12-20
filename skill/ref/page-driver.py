#!/usr/bin/env python3
"""Work a web page through the DevTools protocol: open it, fill fields, click, read the result.

An example, not omabox's API (ref/pages.md): copy it, change it, or use any other DevTools
driver. Standard library only. Run it inside a box, where it starts Chromium itself:

    omabox run -b NAME -- python3 -I - URL --fill CSS TEXT --click CSS --read CSS < page-driver.py

Chromium speaks to it over --remote-debugging-pipe: it reads commands on its fd 3 and writes
replies on its fd 4, each one JSON text ended by a NUL byte. No port: nothing listens, in the box
or outside it. The profile is --profile, in the box's HOME (not under ~/.cache, which a save leaves
out). Prints the --read element's text; exit 1 with the reason when a step times out.
"""
import argparse
import fcntl
import json
import os
import shutil
import subprocess
import sys
import time


class Browser:
    def __init__(self, profile, url):
        exe = shutil.which("chromium") or shutil.which("google-chrome-stable") or shutil.which("chrome")
        if not exe:
            sys.exit("page-driver: no Chromium here (chromium, google-chrome-stable)")
        os.makedirs(profile, exist_ok=True)
        cmd_r, self.w = os.pipe()  # our commands, Chromium's fd 3
        self.r, res_w = os.pipe()  # its replies, Chromium's fd 4

        def at_3_and_4():  # in the child, before exec (fds made by os.pipe close on exec)
            a = fcntl.fcntl(cmd_r, fcntl.F_DUPFD_CLOEXEC, 10)
            b = fcntl.fcntl(res_w, fcntl.F_DUPFD_CLOEXEC, 10)
            os.dup2(a, 3)
            os.dup2(b, 4)

        log = open(os.path.join(profile, "chromium.log"), "ab")
        self.proc = subprocess.Popen(
            [exe, "--remote-debugging-pipe", "--user-data-dir=" + profile, "--no-first-run",
             "--no-default-browser-check", "--password-store=basic", url],
            stdin=subprocess.DEVNULL, stdout=log, stderr=log, close_fds=False, preexec_fn=at_3_and_4)
        os.close(cmd_r)
        os.close(res_w)
        self.buf, self.id = b"", 0

    def send(self, method, session=None, **params):
        """One command; its result. Events in between are dropped: this driver polls the page."""
        self.id += 1
        msg = {"id": self.id, "method": method, "params": params}
        if session:
            msg["sessionId"] = session
        os.write(self.w, json.dumps(msg).encode() + b"\0")
        while True:
            while b"\0" not in self.buf:
                chunk = os.read(self.r, 65536)
                if not chunk:
                    sys.exit("page-driver: Chromium closed the pipe (another one on this --profile? "
                             "its log: chromium.log there)")
                self.buf += chunk
            text, self.buf = self.buf.split(b"\0", 1)
            reply = json.loads(text)
            if reply.get("id") == self.id:
                if "error" in reply:
                    raise RuntimeError(method + ": " + reply["error"]["message"])
                return reply["result"]

    def page(self, timeout):
        """A session on the first tab, once there is one."""
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            tabs = [t for t in self.send("Target.getTargets")["targetInfos"] if t["type"] == "page"]
            if tabs:
                return self.send("Target.attachToTarget", targetId=tabs[0]["targetId"], flatten=True)["sessionId"]
            time.sleep(0.2)
        sys.exit("page-driver: no tab opened in %g s" % timeout)

    def js(self, session, expr):
        r = self.send("Runtime.evaluate", session, expression=expr, returnByValue=True, awaitPromise=True)
        if "exceptionDetails" in r:
            raise RuntimeError(r["exceptionDetails"]["text"])
        return r["result"].get("value")

    def wait(self, session, expr, timeout):
        """Poll EXPR in the page until it is truthy (a navigation in between is retried)."""
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            try:
                v = self.js(session, expr)
                if v:
                    return v
            except RuntimeError:
                pass
            time.sleep(0.2)
        sys.exit("page-driver: timed out after %g s waiting for: %s" % (timeout, expr))

    def close(self):
        try:
            self.send("Browser.close")
        except (RuntimeError, SystemExit, OSError):
            pass
        try:
            self.proc.wait(10)
        except subprocess.TimeoutExpired:
            self.proc.kill()


def main():
    p = argparse.ArgumentParser(description="Open URL in Chromium, fill, click, read; over a DevTools pipe.")
    p.add_argument("url")
    p.add_argument("--fill", nargs=2, action="append", default=[], metavar=("CSS", "TEXT"),
                   help="type TEXT into the field CSS selects (repeatable)")
    p.add_argument("--click", metavar="CSS", help="then click what CSS selects (a submit button, a link)")
    p.add_argument("--read", metavar="CSS", help="then wait for what CSS selects to have text, and print it")
    p.add_argument("--profile", default=os.path.expanduser("~/.config/page-driver"),
                   help="Chromium's profile folder (default ~/.config/page-driver)")
    p.add_argument("--timeout", type=float, default=20, help="seconds for each wait (default 20)")
    p.add_argument("--keep", type=float, default=0, metavar="SECONDS",
                   help="leave the browser open that long at the end (to look at it: omabox shot)")
    a = p.parse_args()

    b = Browser(a.profile, a.url)
    try:
        s = b.page(a.timeout)
        b.wait(s, "document.readyState === 'complete' && location.href !== 'about:blank'", a.timeout)
        for css, text in a.fill:
            q = "document.querySelector(%s)" % json.dumps(css)
            b.wait(s, q + " !== null", a.timeout)
            b.js(s, q + ".focus()")
            b.send("Input.insertText", s, text=text)  # typed, as a person's keys are: input events fire
        if a.click:
            b.wait(s, "document.querySelector(%s) !== null" % json.dumps(a.click), a.timeout)
            b.js(s, "document.querySelector(%s).click()" % json.dumps(a.click))
        if a.read:
            print(b.wait(s, "document.querySelector(%s)?.innerText.trim()" % json.dumps(a.read), a.timeout), flush=True)
        time.sleep(a.keep)
    finally:
        b.close()


if __name__ == "__main__":
    main()
