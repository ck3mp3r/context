class Context < Formula
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"
  version "0.8.3-pre.97"
  license "GPL-2.0"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3-pre.97/context-0.8.3-pre.97-aarch64-darwin.tgz"
      sha256 "37bcc12dc2847a6bd0f18bb9cceda4390acb34cfd18005586433d9c4cf195038"
    else
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3-pre.97/context-0.7.10-x86_64-darwin.tgz"
      sha256 "91bf09cbcf4109ed632c5a70d26de63ad82903c45b582be39a43c2db5bcab399"
    end
  end

  on_linux do
    if Hardware::CPU.intel?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3-pre.97/context-0.8.3-pre.97-x86_64-linux.tgz"
      sha256 "5f5e9dbca25386d92b71bd3b969ce6ba2a2ecd95e4fca15bd2356b273584d9df"
    elsif Hardware::CPU.arm?
      url "https://github.com/ck3mp3r/context/releases/download/v0.8.3-pre.97/context-0.8.3-pre.97-aarch64-linux.tgz"
      sha256 "1297600d45aa2df368a50c952eb8e32da58fb3b87d8df52c1d489a126c939632"
    end
  end

  def install
    bin.install "c5t"
  end

  test do
    system "#{bin}/c5t", "--version"
  end
end
