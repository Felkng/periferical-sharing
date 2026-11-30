class PerifericalSharing < Formula
  desc "Compartilhamento de teclado e mouse na rede local (estilo LocalSend)"
  homepage "https://github.com/MarcosMMarques/periferical-sharing"
  url "https://github.com/MarcosMMarques/periferical-sharing.git", branch: "macos-support"
  head "https://github.com/MarcosMMarques/periferical-sharing.git", branch: "macos-support"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "build", "--release", "-p", "periferical-sharingd", "-p", "periferical-sharing-ctl"
    bin.install "target/release/periferical-sharingd"
    bin.install "target/release/periferical-sharing-ctl"
  end

  def post_install
    (var/"log/periferical-sharing").mkpath
  end

  service do
    run [opt_bin/"periferical-sharingd"]
    keep_alive true
    log_path var/"log/periferical-sharing/daemon.log"
    error_log_path var/"log/periferical-sharing/daemon.err.log"
    environment_variables PERIFERICAL_SHARING_SOCKET: "/tmp/periferical-sharing.sock"
    process_type :interactive
  end

  def caveats
    <<~EOS
      O Periferical Sharing necessita de permissão de Acessibilidade no macOS
      para capturar e sintetizar atalhos e movimentos de teclado e mouse.

      Habilite a permissão em:
        Ajustes do Sistema -> Privacidade e Segurança -> Acessibilidade
        (System Settings -> Privacy & Security -> Accessibility)
      e adicione/marque 'periferical-sharingd'.

      Para iniciar o serviço em segundo plano com o Homebrew:
        brew services start periferical-sharing

      Para verificar o status da conexão e peers na rede:
        periferical-sharing-ctl status

      Para alternar o controle manualmente ou via atalho:
        periferical-sharing-ctl toggle
        (ou pressione Cmd + Ctrl + P)
    EOS
  end

  test do
    assert_match "periferical-sharing-ctl", shell_output("#{bin}/periferical-sharing-ctl --help")
  end
end
