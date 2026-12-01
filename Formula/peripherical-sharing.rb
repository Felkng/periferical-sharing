class PeriphericalSharing < Formula
  desc "Compartilhamento de teclado e mouse na rede local (estilo LocalSend)"
  homepage "https://github.com/felkng/peripherical-sharing"
  url "https://github.com/felkng/peripherical-sharing.git", branch: "main"
  head "https://github.com/felkng/peripherical-sharing.git", branch: "main"
  license "MIT"

  depends_on "rust" => :build

  def install
    system "cargo", "build", "--release", "-p", "peripherical-sharingd", "-p", "peripherical-sharing-ctl"
    bin.install "target/release/peripherical-sharingd"
    bin.install "target/release/peripherical-sharing-ctl"
  end

  def post_install
    (var/"log/peripherical-sharing").mkpath
  end

  service do
    run [opt_bin/"peripherical-sharingd"]
    keep_alive true
    log_path var/"log/peripherical-sharing/daemon.log"
    error_log_path var/"log/peripherical-sharing/daemon.err.log"
    environment_variables PERIPHERICAL_SHARING_SOCKET: "/tmp/peripherical-sharing.sock"
    process_type :interactive
  end

  def caveats
    <<~EOS
      O Peripherical Sharing necessita de permissão de Acessibilidade no macOS
      para capturar e sintetizar atalhos e movimentos de teclado e mouse.

      Habilite a permissão em:
        Ajustes do Sistema -> Privacidade e Segurança -> Acessibilidade
        (System Settings -> Privacy & Security -> Accessibility)
      e adicione/marque 'peripherical-sharingd'.

      Para iniciar o serviço em segundo plano com o Homebrew:
        brew services start peripherical-sharing

      Para verificar o status da conexão e peers na rede:
        peripherical-sharing-ctl status

      Para alternar o controle manualmente ou via atalho:
        peripherical-sharing-ctl toggle
        (ou pressione Cmd + Ctrl + P)
    EOS
  end

  test do
    assert_match "peripherical-sharing-ctl", shell_output("#{bin}/peripherical-sharing-ctl --help")
  end
end
