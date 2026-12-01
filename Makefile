LAN_SUBNET ?= 192.168.1.0/24
PREFIX ?= /usr/local

.PHONY: all deps ui test build release dev package install update enable-services ufw clean \
        macos-deps macos-build macos-install macos-services brew-install

all: build

deps:
	sudo pacman -S --needed rust patchelf pnpm nodejs webkit2gtk-4.1 libevdev libnotify

macos-deps:
	brew install rust node pnpm

brew-install:
	brew tap-new local/periferical-sharing 2>/dev/null || true
	cp Formula/periferical-sharing.rb "$$(brew --repository local/periferical-sharing)/Formula/"
	brew install local/periferical-sharing/periferical-sharing
	brew services start periferical-sharing

macos-build:
	cargo build --release -p periferical-sharingd -p periferical-sharing-ctl

macos-install: macos-build
	install -d "$(PREFIX)/bin"
	install -m 755 target/release/periferical-sharingd "$(PREFIX)/bin/"
	install -m 755 target/release/periferical-sharing-ctl "$(PREFIX)/bin/"
	install -d "$(HOME)/Library/LaunchAgents"
	install -m 644 packaging/com.felkng.periferical-sharingd.plist "$(HOME)/Library/LaunchAgents/"
	launchctl load -w "$(HOME)/Library/LaunchAgents/com.felkng.periferical-sharingd.plist" 2>/dev/null || true
	@echo "Instalação concluída no macOS!"
	@echo "Lembre-se de conceder permissão de Acessibilidade ao periferical-sharingd em:"
	@echo "  Ajustes do Sistema -> Privacidade e Segurança -> Acessibilidade"

macos-services:
	launchctl load -w "$(HOME)/Library/LaunchAgents/com.felkng.periferical-sharingd.plist"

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
