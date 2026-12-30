// omabox-transfer: files dragged or copied from one app to another, in a box (#656).
//
//   omabox-transfer [READY]
//
// Qt (6.12 on) and GTK 4 hand files over as a key from org.freedesktop.portal.FileTransfer, on the
// name org.freedesktop.portal.Documents. xdg-document-portal serves it, but mounts a FUSE folder
// before anything else, and a box has no /dev/fuse (nor should it): it exits as it starts, and a drop
// or a paste of a file silently did nothing. For an app that is not sandboxed FileTransfer needs no
// FUSE (the real one hands back the paths it was given), and no app in a box is one to it: this
// serves that interface alone, as document-portal/file-transfer.c does, on the box's own session bus.
//
// Not served: org.freedesktop.portal.Documents itself (Add, GetMountPoint, ...), which is the FUSE
// folder; its calls get "unknown interface", an error as before.
//
// share/session.sh starts it before anything joins the bus, and waits for READY, made once the name is
// ours; under `up --systemd` it is xdg-document-portal.service's ExecStart, started by the bus.
//
// Refuses outside a box (tools/common/box.h): on the host it would take the real session's name.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/stat.h>
#include <systemd/sd-bus.h>
#include <unistd.h>

#include "../common/box.h"

#define NAME "org.freedesktop.portal.Documents"
#define PATH "/org/freedesktop/portal/documents"
#define IFACE "org.freedesktop.portal.FileTransfer"
#define NOT_ALLOWED "org.freedesktop.portal.Error.NotAllowed"
#define MAX_TRANSFERS 256     // open at once: past it the oldest goes
#define MAX_FILES 65536       // in one transfer

// A key's random bytes, two characters each. 24 characters, as the real portal's: GTK 4 reads the key into a
// buffer that doubles from 16 bytes and does not end it (its NUL is written to a stream already closed), so
// one of 16 or 32 characters came back with what lay after it, and the drop was refused (finding 966).
#define KEY_BYTES 12

struct transfer {
    struct transfer *next;
    char key[2 * KEY_BYTES + 1], *sender, **files;
    size_t n, cap;
    int writable, autostop;
};
static struct transfer *all;  // newest first
static int count;

static void drop(struct transfer *t) {
    for (struct transfer **p = &all; *p; p = &(*p)->next)
        if (*p == t) { *p = t->next; count--; break; }
    for (size_t i = 0; i < t->n; i++) free(t->files[i]);
    free(t->files);
    free(t->sender);
    free(t);
}

// Ends a transfer, and tells the app that started it.
static void stop(sd_bus *bus, struct transfer *t) {
    sd_bus_message *m = NULL;
    if (sd_bus_message_new_signal(bus, &m, PATH, IFACE, "TransferClosed") >= 0 &&
        sd_bus_message_set_destination(m, t->sender) >= 0 && sd_bus_message_append(m, "s", t->key) >= 0)
        sd_bus_send(bus, m, NULL);
    sd_bus_message_unref(m);
    drop(t);
}

static struct transfer *find(const char *key) {
    for (struct transfer *t = all; t; t = t->next)
        if (strcmp(t->key, key) == 0) return t;
    return NULL;
}

static int invalid(sd_bus_error *e) {
    return sd_bus_error_set(e, SD_BUS_ERROR_ACCESS_DENIED, "Invalid transfer");
}

static int on_start(sd_bus_message *m, void *data, sd_bus_error *e) {
    (void)data;
    int writable = 0, autostop = 1, r;
    if ((r = sd_bus_message_enter_container(m, 'a', "{sv}")) < 0) return r;
    while ((r = sd_bus_message_enter_container(m, 'e', "sv")) > 0) {
        const char *k;
        if ((r = sd_bus_message_read(m, "s", &k)) < 0) return r;
        int *to = strcmp(k, "writable") == 0 ? &writable : strcmp(k, "autostop") == 0 ? &autostop : NULL;
        const char *sig = NULL;
        if ((r = sd_bus_message_peek_type(m, NULL, &sig)) < 0) return r;
        r = to && sig && strcmp(sig, "b") == 0 ? sd_bus_message_read(m, "v", "b", to) : sd_bus_message_skip(m, "v");
        if (r < 0 || (r = sd_bus_message_exit_container(m)) < 0) return r;
    }
    if (r < 0) return r;

    unsigned char rnd[KEY_BYTES];
    struct transfer *t = calloc(1, sizeof(*t));
    if (!t || !(t->sender = strdup(sd_bus_message_get_sender(m)))) { free(t); return -ENOMEM; }
    if (getrandom(rnd, sizeof(rnd), 0) != sizeof(rnd)) {
        free(t->sender);
        free(t);
        return sd_bus_error_set_errno(e, EIO);
    }
    for (size_t i = 0; i < sizeof(rnd); i++) sprintf(t->key + 2 * i, "%02x", rnd[i]);
    t->writable = writable;
    t->autostop = autostop;
    t->next = all;
    all = t;
    if (++count > MAX_TRANSFERS) {
        struct transfer *old = all;
        while (old->next) old = old->next;
        stop(sd_bus_message_get_bus(m), old);
    }
    return sd_bus_reply_method_return(m, "s", t->key);
}

// The path of an fd an app passed, for a regular file or a folder still where it was; NULL: not one.
static char *path_of(int fd) {
    char link[64], p[PATH_MAX];
    struct stat a, b;
    snprintf(link, sizeof(link), "/proc/self/fd/%d", fd);
    ssize_t n = readlink(link, p, sizeof(p) - 1);
    if (n <= 0 || p[0] != '/') return NULL;
    p[n] = 0;
    if (fstat(fd, &a) != 0 || !(S_ISREG(a.st_mode) || S_ISDIR(a.st_mode))) return NULL;
    if (lstat(p, &b) != 0 || a.st_dev != b.st_dev || a.st_ino != b.st_ino) return NULL;
    return strdup(p);
}

static int on_add(sd_bus_message *m, void *data, sd_bus_error *e) {
    (void)data;
    const char *key;
    int r = sd_bus_message_read(m, "s", &key), fd;
    if (r < 0) return r;
    struct transfer *t = find(key);
    if (!t || strcmp(t->sender, sd_bus_message_get_sender(m)) != 0) return invalid(e);
    if ((r = sd_bus_message_enter_container(m, 'a', "h")) < 0) return r;
    while ((r = sd_bus_message_read(m, "h", &fd)) > 0) {
        char *p = path_of(fd);
        // A file the user may not write is refused to an app that offers it writable (Qt always does),
        // as on a desktop. One on a mount that is read-only only in the box (the repo) is not.
        if (!p || t->n >= MAX_FILES || (t->writable && access(p, W_OK) != 0 && errno != EROFS)) {
            free(p);
            return sd_bus_error_set(e, NOT_ALLOWED, "Can't export file");
        }
        if (t->n == t->cap) {
            size_t cap = t->cap ? t->cap * 2 : 16;
            char **f = realloc(t->files, cap * sizeof(*f));
            if (!f) { free(p); return -ENOMEM; }
            t->files = f;
            t->cap = cap;
        }
        t->files[t->n++] = p;
    }
    if (r < 0) return r;
    return sd_bus_reply_method_return(m, "");
}

static int on_retrieve(sd_bus_message *m, void *data, sd_bus_error *e) {
    (void)data;
    const char *key;
    sd_bus_message *reply = NULL;
    int r = sd_bus_message_read(m, "s", &key);
    if (r < 0) return r;
    struct transfer *t = find(key);
    if (!t) return invalid(e);
    if ((r = sd_bus_message_new_method_return(m, &reply)) >= 0 &&
        (r = sd_bus_message_open_container(reply, 'a', "s")) >= 0) {
        for (size_t i = 0; r >= 0 && i < t->n; i++) r = sd_bus_message_append_basic(reply, 's', t->files[i]);
        if (r >= 0) r = sd_bus_message_close_container(reply);
        if (r >= 0) r = sd_bus_send(NULL, reply, NULL);
    }
    sd_bus_message_unref(reply);
    if (r >= 0 && t->autostop) stop(sd_bus_message_get_bus(m), t);
    return r < 0 ? r : 1;
}

static int on_stop(sd_bus_message *m, void *data, sd_bus_error *e) {
    (void)data;
    const char *key;
    int r = sd_bus_message_read(m, "s", &key);
    if (r < 0) return r;
    struct transfer *t = find(key);
    if (!t) return invalid(e);
    stop(sd_bus_message_get_bus(m), t);
    return sd_bus_reply_method_return(m, "");
}

// An app that left the bus takes its transfers with it.
static int on_owner(sd_bus_message *m, void *data, sd_bus_error *e) {
    (void)data;
    (void)e;
    const char *name, *was, *now;
    if (sd_bus_message_read(m, "sss", &name, &was, &now) < 0 || *now) return 0;
    for (struct transfer *t = all, *next; t; t = next) {
        next = t->next;
        if (strcmp(t->sender, name) == 0) drop(t);
    }
    return 0;
}

static int version(sd_bus *bus, const char *path, const char *iface, const char *prop, sd_bus_message *reply,
                   void *data, sd_bus_error *e) {
    (void)bus, (void)path, (void)iface, (void)prop, (void)data, (void)e;
    return sd_bus_message_append(reply, "u", 1);
}

static const sd_bus_vtable vtable[] = {
    SD_BUS_VTABLE_START(0),
    SD_BUS_METHOD("StartTransfer", "a{sv}", "s", on_start, SD_BUS_VTABLE_UNPRIVILEGED),
    SD_BUS_METHOD("AddFiles", "saha{sv}", "", on_add, SD_BUS_VTABLE_UNPRIVILEGED),
    SD_BUS_METHOD("RetrieveFiles", "sa{sv}", "as", on_retrieve, SD_BUS_VTABLE_UNPRIVILEGED),
    SD_BUS_METHOD("StopTransfer", "s", "", on_stop, SD_BUS_VTABLE_UNPRIVILEGED),
    SD_BUS_SIGNAL("TransferClosed", "s", 0),
    SD_BUS_PROPERTY("version", "u", version, 0, SD_BUS_VTABLE_PROPERTY_CONST),
    SD_BUS_VTABLE_END,
};

int main(int argc, char **argv) {
    if (argc > 2) {
        fprintf(stderr, "usage: omabox-transfer [READY]\n");
        return 2;
    }
    if (!omabox_inside_box()) {
        fprintf(stderr, "omabox-transfer: only runs inside an omabox box\n");
        return 2;
    }
    sd_bus *bus = NULL;
    int r;
    if ((r = sd_bus_open_user(&bus)) < 0 ||
        (r = sd_bus_add_object_vtable(bus, NULL, PATH, IFACE, vtable, NULL)) < 0 ||
        (r = sd_bus_match_signal(bus, NULL, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                                 "NameOwnerChanged", on_owner, NULL)) < 0 ||
        (r = sd_bus_request_name(bus, NAME, 0)) < 0) {
        fprintf(stderr, "omabox-transfer: the session bus: %s\n", strerror(-r));
        return 1;
    }
    if (argc == 2) {
        int fd = open(argv[1], O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC | O_NOFOLLOW, 0644);
        if (fd >= 0) close(fd);
    }
    for (;;) {
        if ((r = sd_bus_process(bus, NULL)) < 0) break;
        if (r == 0 && (r = sd_bus_wait(bus, UINT64_MAX)) < 0 && r != -EINTR) break;
    }
    return 0;
}
