# Omarchy's aquamarine patches

Omarchy's `aquamarine 0.16.0-1.3` is hyprwm's v0.16.0 with these six patches, applied in this
order (the numbers in front are omabox's, for the order). Its Hyprland is built against them: they add
a virtual method to `Aquamarine::IOutput` (`showsAdoptedPicture`) under the same soname,
`libaquamarine.so.15`, so a plain v0.16.0 cannot back that Hyprland (findings 766 and 767, #504).
`omabox setup --aquamarine` applies them under omabox's own patches when the aquamarine Hyprland
loads exports that method (`install.rs`'s `AQ_SOURCES`).

Copied unchanged from [omarchy-pkgs](https://github.com/omacom/omarchy-pkgs)
`pkgbuilds/aquamarine/` at `43d59acb`; their sha256 sums are the ones its PKGBUILD lists.
omarchy-pkgs is under the MIT license:

    Copyright (c) David Heinemeier Hansson

    Permission is hereby granted, free of charge, to any person obtaining
    a copy of this software and associated documentation files (the
    "Software"), to deal in the Software without restriction, including
    without limitation the rights to use, copy, modify, merge, publish,
    distribute, sublicense, and/or sell copies of the Software, and to
    permit persons to whom the Software is furnished to do so, subject to
    the following conditions:

    The above copyright notice and this permission notice shall be
    included in all copies or substantial portions of the Software.

    THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
    EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
    MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
    NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE
    LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
    OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
    WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
