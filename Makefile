PREFIX ?= $(HOME)/.local
APP_ID := io.github.skyreader.SkyReader

.PHONY: build check install
build:
	pkg-config --atleast-version=1.5 libadwaita-1
	pkg-config --atleast-version=1.0.23 libusb-1.0
	cargo build --locked --release

check:
	cargo fmt --check
	cargo clippy --locked --all-targets --all-features -- -D warnings
	cargo test --locked --workspace

install: build
	install -Dm755 target/release/skyreader "$(DESTDIR)$(PREFIX)/bin/skyreader"
	install -Dm644 data/$(APP_ID).desktop "$(DESTDIR)$(PREFIX)/share/applications/$(APP_ID).desktop"
	install -Dm644 data/$(APP_ID).svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(APP_ID).svg"
	install -Dm644 LICENSE "$(DESTDIR)$(PREFIX)/share/licenses/skyreader/LICENSE"

.PHONY: portal-access
portal-access:
	sudo install -Dm644 data/70-skyreader.rules /etc/udev/rules.d/70-skyreader.rules
	sudo udevadm control --reload-rules
	@set -e; for device in /sys/bus/usb/devices/*; do \
		test -r "$$device/idVendor" || continue; \
		grep -qx '1430' "$$device/idVendor" && grep -qx '0150' "$$device/idProduct" || continue; \
		sudo udevadm trigger --subsystem-match=usb --attr-match=idVendor=1430 --attr-match=idProduct=0150 --action=add --settle "$$device"; \
		node="/dev/$$(sed -n 's/^DEVNAME=//p' "$$device/uevent")"; \
		if test -r "$$node" && test -w "$$node"; then \
			echo "Portal access verified on $$node"; \
		else \
			echo "Access still denied on $$node. Reconnect the portal and check your desktop session." >&2; exit 1; \
		fi; \
	done
