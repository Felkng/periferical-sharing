LAN_SUBNET ?= 192.168.1.0/24

.PHONY: all deps ui test build release dev package install update enable-services ufw clean

all: build

deps:
	sudo pacman -S --needed rust patchelf pnpm nodejs webkit2gtk-4.1 libevdev libnotify

ui:
	pnpm --dir ui install --frozen-lockfile || pnpm --dir ui install
	pnpm --dir ui build

test:
	cargo test --workspace

build: ui
	cargo build --workspace

release: ui
	cargo build --release --workspace

dev:
	pnpm --dir ui dev

package:
	cd packaging && makepkg -sf

install: deps
	cd packaging && makepkg -si
	$(MAKE) enable-services
	$(MAKE) ufw

update:
	git pull --ff-only origin main
	cd packaging && makepkg -sfi
	$(MAKE) ufw
	sudo systemctl restart periferical-sharingd
	systemctl --user restart periferical-sharing-notify

enable-services:
	sudo systemctl enable --now periferical-sharingd
	systemctl --user enable --now periferical-sharing-notify

ufw:
	@if command -v ufw >/dev/null 2>&1; then \
		sudo ufw allow from $(LAN_SUBNET) to any port 53318 proto udp comment 'periferical-sharing discovery'; \
		sudo ufw allow from $(LAN_SUBNET) to any port 53319 proto tcp comment 'periferical-sharing tls'; \
		sudo ufw allow from $(LAN_SUBNET) to any port 4713 proto tcp comment 'periferical-sharing pipewire audio'; \
	else \
		echo "ufw não encontrado, pulando configuração de firewall."; \
	fi

clean:
	cargo clean
	rm -rf ui/dist packaging/pkg packaging/src packaging/*.pkg.tar.*
