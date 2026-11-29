class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.0"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0/context-0.8.0-aarch64-darwin.tgz"
      sha256 "935499a551987b19f314a295cf76e7051303f035ccd6f44b849a6577a9b89176"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0/context-0.8.0-x86_64-linux.tgz"
      sha256 "e8f3c233e308bfea1094c1d446a260ec8b8e43756394b696dc0d2a06cb6ae416"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0/context-0.8.0-aarch64-linux.tgz"
      sha256 "706e1a25e5399b0f5215c40b58da9f7451063b59d9ecbf3cbf832e441e28c6d7"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
