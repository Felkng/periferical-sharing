# Peripherical Sharing

Aplicação para compartilhar teclado e mouse entre computadores (**Linux** e **macOS**) na mesma rede Wi-Fi/LAN.

Compatível com compartilhamento bidirecional:
* **Linux ⇄ Linux** (Arch, Ubuntu, Fedora, etc.)
* **macOS ⇄ macOS** (Apple Silicon M1/M2/M3/M4 e Intel)
* **Linux ⇄ macOS** (compartilhe o teclado e mouse do seu Mac no Linux ou do seu PC Linux no Mac)

## Recursos

* **Descoberta automática na LAN** (UDP `53318`) sem precisar digitar IP ou configurar Avahi/Bonjour manualmente.
* **Pareamento seguro com TLS** (TCP `53319`) e verificação de código fingerprint de 8 caracteres.
* **Execução contínua em segundo plano**:
  * No **Linux**: via `systemd` (`peripherical-sharingd`)
  * No **macOS**: via `launchd` ou `brew services` (`peripherical-sharing`)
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
brew install "$PWD/Formula/peripherical-sharing.rb"
```

Se preferir registrar o repositório como um Tap local do Homebrew:
```bash
brew tap-new local/peripherical-sharing
cp Formula/peripherical-sharing.rb "$(brew --repository local/peripherical-sharing)/Formula/"
brew install local/peripherical-sharing/peripherical-sharing
```

### Iniciar o serviço em segundo plano no macOS

```bash
brew services start peripherical-sharing
```

Para parar ou reiniciar:
```bash
brew services restart peripherical-sharing
brew services stop peripherical-sharing
```

### Opção 2: Instalação Manual com Makefile

```bash
make macos-deps     # instala dependências (rust, node, pnpm)
make macos-install  # compila, instala em /usr/local/bin e registra o LaunchAgent
```

### ⚠️ Permissão de Acessibilidade no macOS

No macOS, para permitir que o daemon capture atalhos globais e intercepte/sintetize eventos de teclado e mouse, você precisa conceder permissão de Acessibilidade:

1. Abra **Ajustes do Sistema** (System Settings) → **Privacidade e Segurança** (Privacy & Security) → **Acessibilidade** (Accessibility).
2. Clique no `+` e adicione `/usr/local/bin/peripherical-sharingd` (ou o executável instalado pelo Homebrew em `$(brew --prefix)/bin/peripherical-sharingd`).
3. Certifique-se de que a chave está **ativada** (azul).

---

## Instalação no Arch Linux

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

1. Inicie o daemon nos computadores que deseja conectar (`brew services start peripherical-sharing` no macOS ou `sudo systemctl start peripherical-sharingd` no Linux).
2. Na aba **Rede Local**, clique em **Parear** no computador encontrado e clique em **Aceitar e Salvar** no outro. Sem a interface (por exemplo, no macOS instalado pelo Homebrew), use o CLI:
   ```bash
   peripherical-sharing-ctl status                 # lista os computadores descobertos e o device_id
   peripherical-sharing-ctl pair <device_id>       # no computador que pede o pareamento
   peripherical-sharing-ctl accept                 # no computador que recebe o pedido
   ```
3. Pronto! Você já pode fechar o aplicativo nos dois computadores. A conexão ficará salva e ativa em segundo plano.
4. Pressione o atalho para alternar os periféricos para o computador conectado, e o mesmo atalho novamente para retornar ao computador inicial:
   * No Linux: **`Super + Ctrl + P`**
   * No macOS: **`Cmd + Ctrl + P`**
  


https://github.com/user-attachments/assets/2d45ea68-37a2-42cb-a323-3e205dd32f5b



