cask "context" do
  version "0.8.3"

  on_arm do
    sha256 "ad3cf3b9f82df282ab883d82f8b83a4efe82bf2370bb07e5a83a0591f0780c87"

    url "https://github.com/ck3mp3r/context/releases/download/v0.8.3/context-0.8.3-aarch64-darwin.dmg"
  end

  name "Context"
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"

  depends_on :macos

  app "Context.app"
  binary "#{appdir}/Context.app/Contents/MacOS/c5t", target: "c5t"
end
