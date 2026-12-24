class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.3"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3/context-0.8.3-aarch64-darwin.tgz"
      sha256 "bf10c2a913cd2ebeb7c0e6e3f74eb77a68c5d95abaa281445ae507234ca5663b"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3/context-0.8.3-x86_64-linux.tgz"
      sha256 "a6b60b5e946b7fa603d908ddfaee6ba0f4779f26ac087c4f9082330249dca7b9"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3/context-0.8.3-aarch64-linux.tgz"
      sha256 "d050e539af383ff54a544f43ef1c5239009fddaeaf1023add05315d156e65083"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
