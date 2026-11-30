class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.1"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1/context-0.8.1-aarch64-darwin.tgz"
      sha256 "dae1df8896f06831a5aa4e89ff211b25cc03431bcefd6aab6be77b66e491ab88"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1/context-0.8.1-x86_64-linux.tgz"
      sha256 "dd636b2341936032b4348a8e8a434d184938a0acb8dca656cf59956e596201c4"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1/context-0.8.1-aarch64-linux.tgz"
      sha256 "1c3586aae51a3fa925bfde0dd4e5ca9f61f6879af0742a709223e61bc71bcd9b"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
