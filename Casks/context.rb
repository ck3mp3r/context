cask "context" do
  version "0.8.0"

  on_arm do
    sha256 "087caebfa1504543bcebba5e80dfe9caf0555e2b7c44c54f62080a0a1d00e45c"

    url "https://github.com/ck3mp3r/context/releases/download/v0.8.0/context-0.8.0-aarch64-darwin.dmg"
  end

  name "Context"
  desc "Task management and knowledge tracking system for AI-assisted workflows"
  homepage "https://github.com/ck3mp3r/context"

  depends_on :macos

  app "Context.app"
  binary "#{appdir}/Context.app/Contents/MacOS/c5t", target: "c5t"
end
