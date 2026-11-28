class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.0-pre.91"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0-pre.91/context-0.8.0-pre.91-aarch64-darwin.tgz"
      sha256 "aaf143ace66909ba1519acb42d4d75e4fd5017d4ffe0faf24deedfbf3002dcf7"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0-pre.91/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0-pre.91/context-0.8.0-pre.91-x86_64-linux.tgz"
      sha256 "e5cf61ca3ba6be8544508801d5a2457065ef8f072f12162b232e6806c4e81d9a"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.0-pre.91/context-0.8.0-pre.91-aarch64-linux.tgz"
      sha256 "f121a8e3e8518ca6ff99d83c69d8d9a6091f301823a0242cda33a322345ea0be"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
