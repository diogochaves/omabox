CFLAGS ?= -O2 -Wall -Wextra
omabox-transfer: transfer.c ../common/box.h
	$(CC) $(CFLAGS) $(CPPFLAGS) $(LDFLAGS) -o $@ transfer.c $$(pkg-config --cflags --libs libsystemd)
clean:
	rm -f omabox-transfer
.PHONY: clean
