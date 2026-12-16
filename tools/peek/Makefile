CFLAGS ?= -O2 -Wall -Wextra
# (--take's two, #591: the protocol files the keyboard and pointer tools build from)
PROTOS = wlr-screencopy-unstable-v1 xdg-shell xdg-output-unstable-v1 virtual-keyboard-unstable-v1 wlr-virtual-pointer-unstable-v1
GEN = $(PROTOS:%=%-client-protocol.h) $(PROTOS:%=%-protocol.c)
vpath %.xml ../keyboard ../pointer
omabox-peek: peek.c font8x8.h ../common/roundtrip.h $(GEN)
	$(CC) $(CFLAGS) $(CPPFLAGS) $(LDFLAGS) -o $@ peek.c $(PROTOS:%=%-protocol.c) $$(pkg-config --cflags --libs wayland-client)
%-client-protocol.h: %.xml
	wayland-scanner client-header $< $@
%-protocol.c: %.xml
	wayland-scanner private-code $< $@
clean:
	rm -f omabox-peek $(GEN)
.PHONY: clean
