cask "context" do
  version "0.8.2"

  on_arm do
    sha256 "4520d851331a67b2bfba1ba52be1ae43860697105fdc77d96429519e86eef4eb"

    url "https://github.com/ck3mp3r/context/releases/download/v0.8.2/context-0.8.2-aarch64-darwin.dmg"
  end

  name "Context"
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"

  depends_on :macos

  app "Context.app"
  binary "#{appdir}/Context.app/Contents/MacOS/c5t", target: "c5t"
end
