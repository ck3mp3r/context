cask "context" do
  version "0.8.1"

  on_arm do
    sha256 "6c28f57ff8be95ca3957d1862385fb6d4d8d83dad101459d41c75b23b395e73a"

    url "https://github.com/ck3mp3r/context/releases/download/v0.8.1/context-0.8.1-aarch64-darwin.dmg"
  end

  name "Context"
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"

  depends_on :macos

  app "Context.app"
  binary "#{appdir}/Context.app/Contents/MacOS/c5t", target: "c5t"
end
