# Periferical Sharing

Aplicação desktop Linux para compartilhar teclado e mouse entre computadores **Arch Linux** na mesma rede Wi-Fi/LAN, inspirada no **LocalSend**.

## Recursos

* **Descoberta automática na LAN** (UDP `53318`) sem precisar digitar IP ou configurar Avahi.
* **Pareamento seguro com TLS** (TCP `53319`) e verificação de código fingerprint de 8 caracteres.
* **Execução contínua em segundo plano** via `systemd` (`periferical-sharingd`), reconectando automaticamente aos dispositivos salvos ao iniciar o computador.
* **Alternância exclusiva por atalho** (padrão `Super + Ctrl + P`), funcionando nos dois sentidos (PC para Notebook e Notebook para PC) sem troca acidental pelas bordas da tela.
* **Failsafe automático:** se a rede cair ou o dispositivo remoto desconectar, teclado e mouse retornam imediatamente para o computador local.
* **Notificações desktop** integradas via `notify-send` (`swaync`).

## Instalação no Arch Linux (PC e Notebook)

Um único comando instala as dependências ausentes, compila e instala o pacote, ativa os serviços em segundo plano no boot e libera as portas locais no `ufw` (caso instalado):

```bash
make install
```

Se a sua rede local usar outra faixa de IP (o padrão é `192.168.1.0/24`), basta informar:

```bash
make install LAN_SUBNET=192.168.0.0/24
```

### Atualizar para a versão mais recente

```bash
make update
```

## Como usar

1. Abra o **Periferical Sharing** nos dois computadores (pelo `walker` ou terminal: `periferical-sharing`).
2. Na aba **Rede Local**, clique em **Parear** no computador encontrado e clique em **Aceitar e Salvar** no outro.
3. Pronto! Você já pode fechar o aplicativo nos dois computadores. A conexão ficará salva e ativa em segundo plano.
4. Pressione **`Super + Ctrl + P`** para alternar teclado e mouse para o notebook, e **`Super + Ctrl + P`** novamente para retornar ao PC.
