CFLAGS ?= -O2 -Wall -Wextra
omabox-tree: tree.c controls.h ../common/box.h
	$(CC) $(CFLAGS) $(CPPFLAGS) $(LDFLAGS) -o $@ tree.c $$(pkg-config --cflags --libs atspi-2 gio-2.0) -lm
clean:
	rm -f omabox-tree
.PHONY: clean
