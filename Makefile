LAN_SUBNET ?= 192.168.1.0/24
PREFIX ?= /usr/local

.PHONY: all deps ui test build release dev package install update migrate-legacy enable-services ufw clean \
        macos-deps macos-build macos-install macos-services brew-install

all: build

deps:
	sudo pacman -S --needed rust patchelf pnpm nodejs webkit2gtk-4.1 libevdev libnotify

macos-deps:
	brew install rust node pnpm

brew-install:
	brew tap-new local/peripherical-sharing 2>/dev/null || true
	cp Formula/peripherical-sharing.rb "$$(brew --repository local/peripherical-sharing)/Formula/"
	brew install local/peripherical-sharing/peripherical-sharing
	brew services start peripherical-sharing

macos-build:
	cargo build --release -p peripherical-sharingd -p peripherical-sharing-ctl

macos-install: macos-build
	install -d "$(PREFIX)/bin"
	install -m 755 target/release/peripherical-sharingd "$(PREFIX)/bin/"
	install -m 755 target/release/peripherical-sharing-ctl "$(PREFIX)/bin/"
	install -d "$(HOME)/Library/LaunchAgents"
	install -m 644 packaging/com.felkng.peripherical-sharingd.plist "$(HOME)/Library/LaunchAgents/"
	launchctl load -w "$(HOME)/Library/LaunchAgents/com.felkng.peripherical-sharingd.plist" 2>/dev/null || true
	@echo "Instalação concluída no macOS!"
	@echo "Lembre-se de conceder permissão de Acessibilidade ao peripherical-sharingd em:"
	@echo "  Ajustes do Sistema -> Privacidade e Segurança -> Acessibilidade"

macos-services:
	launchctl load -w "$(HOME)/Library/LaunchAgents/com.felkng.peripherical-sharingd.plist"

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

migrate-legacy:
	@ORIGIN_URL="$$(git remote get-url origin 2>/dev/null || true)"; \
	if echo "$$ORIGIN_URL" | grep -q 'periferical-sharing'; then \
		NEW_URL="$$(echo "$$ORIGIN_URL" | sed 's/periferical-sharing/peripherical-sharing/g')"; \
		echo "Atualizando URL do git remote origin para peripherical-sharing..."; \
		git remote set-url origin "$$NEW_URL"; \
	fi
	@if [ "$$(uname -s)" = "Linux" ]; then \
		if pacman -Q periferical-sharing >/dev/null 2>&1 || [ -f /usr/lib/systemd/system/periferical-sharingd.service ]; then \
			echo "Detectada instalação antiga (periferical-sharing). Migrando para peripherical-sharing..."; \
			sudo systemctl disable --now periferical-sharingd 2>/dev/null || true; \
			systemctl --user disable --now periferical-sharing-notify 2>/dev/null || true; \
			sudo pacman -Rns --noconfirm periferical-sharing 2>/dev/null || true; \
		fi; \
		if [ -d /var/lib/periferical-sharing ] && [ ! -d /var/lib/peripherical-sharing ]; then \
			echo "Migrando dados e pareamentos de /var/lib/periferical-sharing..."; \
			sudo mv /var/lib/periferical-sharing /var/lib/peripherical-sharing; \
		fi; \
	elif [ "$$(uname -s)" = "Darwin" ]; then \
		if [ -f "$(HOME)/Library/LaunchAgents/com.felkng.periferical-sharingd.plist" ]; then \
			echo "Detectada instalação antiga no macOS (periferical-sharing). Migrando..."; \
			launchctl unload -w "$(HOME)/Library/LaunchAgents/com.felkng.periferical-sharingd.plist" 2>/dev/null || true; \
			rm -f "$(HOME)/Library/LaunchAgents/com.felkng.periferical-sharingd.plist"; \
			rm -f "$(PREFIX)/bin/periferical-sharingd" "$(PREFIX)/bin/periferical-sharing-ctl"; \
		fi; \
		if [ -d "$(HOME)/Library/Application Support/periferical-sharing" ] && [ ! -d "$(HOME)/Library/Application Support/peripherical-sharing" ]; then \
			mv "$(HOME)/Library/Application Support/periferical-sharing" "$(HOME)/Library/Application Support/peripherical-sharing"; \
		fi; \
	fi

update: migrate-legacy
	git pull --ff-only origin main
	@if [ "$$(uname -s)" = "Darwin" ]; then \
		$(MAKE) macos-install; \
	else \
		(cd packaging && makepkg -sfi); \
		$(MAKE) ufw; \
		$(MAKE) enable-services; \
		sudo systemctl restart peripherical-sharingd; \
		systemctl --user restart peripherical-sharing-notify; \
	fi

enable-services:
	sudo systemctl enable --now peripherical-sharingd
	systemctl --user enable --now peripherical-sharing-notify

ufw:
	@if command -v ufw >/dev/null 2>&1; then \
		sudo ufw allow from $(LAN_SUBNET) to any port 53318 proto udp comment 'peripherical-sharing discovery'; \
		sudo ufw allow from $(LAN_SUBNET) to any port 53319 proto tcp comment 'peripherical-sharing tls'; \
		sudo ufw allow from $(LAN_SUBNET) to any port 4713 proto tcp comment 'peripherical-sharing pipewire audio'; \
	else \
		echo "ufw não encontrado, pulando configuração de firewall."; \
	fi

clean:
	cargo clean
	rm -rf ui/dist packaging/pkg packaging/src packaging/*.pkg.tar.*
