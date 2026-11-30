# Periferical Sharing

Aplicação para compartilhar teclado e mouse entre computadores (**Linux** e **macOS**) na mesma rede Wi-Fi/LAN, inspirada no **LocalSend**.

Compatível com compartilhamento bidirecional:
* **Linux ⇄ Linux** (Arch, Ubuntu, Fedora, etc.)
* **macOS ⇄ macOS** (Apple Silicon M1/M2/M3/M4 e Intel)
* **Linux ⇄ macOS** (compartilhe o teclado e mouse do seu Mac no Linux ou do seu PC Linux no Mac)

## Recursos

* **Descoberta automática na LAN** (UDP `53318`) sem precisar digitar IP ou configurar Avahi/Bonjour manualmente.
* **Pareamento seguro com TLS** (TCP `53319`) e verificação de código fingerprint de 8 caracteres.
* **Execução contínua em segundo plano**:
  * No **Linux**: via `systemd` (`periferical-sharingd`)
  * No **macOS**: via `launchd` ou `brew services` (`periferical-sharing`)
* **Alternância exclusiva por atalho** (`Super + Ctrl + P` no Linux / `Cmd + Ctrl + P` no macOS), funcionando nos dois sentidos sem troca acidental pelas bordas da tela.
* **Failsafe automático:** se a rede cair ou o dispositivo remoto desconectar, teclado e mouse retornam imediatamente para o computador local.
* **Notificações nativas:**
  * No Linux: via `notify-send` / `swaync`
  * No macOS: via AppleScript Notification Center nativo

---

## Instalação no macOS (via Homebrew)

### Opção 1: Diretamente com a Fórmula Homebrew (Recomendado)

Você pode instalar com o Homebrew diretamente a partir do repositório:

```bash
# Método 1 (Automático via make):
make brew-install

# Método 2 (Direto com Homebrew):
brew install "$PWD/Formula/periferical-sharing.rb"
```

Se preferir registrar o repositório como um Tap local do Homebrew:
```bash
brew tap-new local/periferical-sharing
cp Formula/periferical-sharing.rb "$(brew --repository local/periferical-sharing)/Formula/"
brew install local/periferical-sharing/periferical-sharing
```

### Iniciar o serviço em segundo plano no macOS

```bash
brew services start periferical-sharing
```

Para parar ou reiniciar:
```bash
brew services restart periferical-sharing
brew services stop periferical-sharing
```

### Opção 2: Instalação Manual com Makefile

```bash
make macos-deps     # instala dependências (rust, node, pnpm)
make macos-install  # compila, instala em /usr/local/bin e registra o LaunchAgent
```

### ⚠️ Permissão de Acessibilidade no macOS

No macOS, para permitir que o daemon capture atalhos globais e intercepte/sintetize eventos de teclado e mouse, você precisa conceder permissão de Acessibilidade:

1. Abra **Ajustes do Sistema** (System Settings) → **Privacidade e Segurança** (Privacy & Security) → **Acessibilidade** (Accessibility).
2. Clique no `+` e adicione `/usr/local/bin/periferical-sharingd` (ou o executável instalado pelo Homebrew em `$(brew --prefix)/bin/periferical-sharingd`).
3. Certifique-se de que a chave está **ativada** (azul).

---

## Instalação no Arch Linux (PC e Notebook)

Um único comando instala as dependências ausentes, compila e instala o pacote, ativa os serviços em segundo plano no boot e libera as portas locais no `ufw` (caso instalado):

```bash
make install
```

Se a sua rede local usar outra faixa de IP (o padrão é `192.168.1.0/24`), basta informar:

```bash
make install LAN_SUBNET=192.168.0.0/24
```

### Atualizar para a versão mais recente no Arch

```bash
make update
```

---

## Como usar

1. Inicie o daemon nos computadores que deseja conectar (`brew services start periferical-sharing` no macOS ou `sudo systemctl start periferical-sharingd` no Linux).
2. Abra a interface do **Periferical Sharing** ou use o CLI `periferical-sharing-ctl`:
   ```bash
   periferical-sharing-ctl status
   ```
3. Para parear com um computador descoberto na rede:
   ```bash
   periferical-sharing-ctl pair <device_id>
   ```
4. Pressione o atalho:
   * No Linux: **`Super + Ctrl + P`**
   * No macOS: **`Cmd + Ctrl + P`**
   para transferir o controle de teclado e mouse para o outro computador, e o mesmo atalho para retornar!
