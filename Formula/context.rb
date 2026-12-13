class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.2"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.2/context-0.8.2-aarch64-darwin.tgz"
      sha256 "131c52e70aa412670990b857a2052a8d9b19de3cd5a5c84cf2eb8d834294607c"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.2/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.2/context-0.8.2-x86_64-linux.tgz"
      sha256 "8acf7f7f6bcf20f81b6bef31e65b6fcdb86b1bf49db614579aa0c2dbd9e0406f"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.2/context-0.8.2-aarch64-linux.tgz"
      sha256 "79f59771b660932f4c149e1a27e977413be559bcbbb9383d10bfefbea09a0ab2"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
