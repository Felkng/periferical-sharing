.PHONY: all ui test build release dev package install enable-services ufw clean

all: build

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

install:
	cd packaging && makepkg -si

enable-services:
	sudo systemctl enable --now periferical-sharingd
	systemctl --user enable --now periferical-sharing-notify

ufw:
	sudo ufw allow from 192.168.1.0/24 to any port 53318 proto udp comment 'periferical-sharing discovery'
	sudo ufw allow from 192.168.1.0/24 to any port 53319 proto tcp comment 'periferical-sharing tls'

clean:
	cargo clean
	rm -rf ui/dist packaging/pkg packaging/src packaging/*.pkg.tar.*
