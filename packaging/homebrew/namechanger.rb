# Copy to Casks/namechanger.rb in coderscantina/homebrew-tap. After each release, set version
# and sha256 from the release workflow's run summary.
cask "namechanger" do
  version "26.11.28"
  sha256 "57dfd200518fd3faa57e9bb6240419e6c72ee110177b2497cb1312ecc641ddd6"

  url "https://github.com/coderscantina/namechanger/releases/download/v#{version}/NameChanger-#{version}.dmg"
  name "NameChanger"
  desc "Batch file renamer with a rule list that reads like the name it builds"
  homepage "https://github.com/coderscantina/namechanger"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :tahoe

  app "NameChanger.app"
  binary "#{appdir}/NameChanger.app/Contents/MacOS/namechanger"

  zap trash: [
    "~/Library/Application Support/com.coderscantina.namechanger",
    "~/Library/Caches/com.coderscantina.namechanger",
    "~/Library/Preferences/com.coderscantina.namechanger.plist",
    "~/Library/Saved Application State/com.coderscantina.namechanger.savedState",
  ]
end
