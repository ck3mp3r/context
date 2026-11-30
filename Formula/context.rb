class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.1-pre.94"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1-pre.94/context-0.8.1-pre.94-aarch64-darwin.tgz"
      sha256 "2ea07b41687de9e42ad4c2f3637268e0e1589807ad9c17e5a5ecd4d59a355bd9"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1-pre.94/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1-pre.94/context-0.8.1-pre.94-x86_64-linux.tgz"
      sha256 "7d30d74d22a90ea4f08911a5e254b4514965c9ea6afd45f97a1e58e877cd087b"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.1-pre.94/context-0.8.1-pre.94-aarch64-linux.tgz"
      sha256 "443e4f57b412ef3dce977629f5f2b2c09ab5657081b29a1541f4f7832c8999d0"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
