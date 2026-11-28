# Copy to Casks/namechanger.rb in coderscantina/homebrew-tap. After each release, set version
# and sha256 from the release workflow's run summary.
cask "namechanger" do
  version "26.11.28,0000000"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/coderscantina/namechanger/releases/download/v#{version.csv.first}-#{version.csv.second}/NameChanger-#{version.csv.first}.dmg"
  name "NameChanger"
  desc "Batch file renamer with a rule list that reads like the name it builds"
  homepage "https://github.com/coderscantina/namechanger"

  livecheck do
    url :url
    regex(/^v(\d+(?:\.\d+)+)-(\h+)$/i)
    strategy :github_latest do |json, regex|
      match = json["tag_name"]&.match(regex)
      next if match.blank?

      "#{match[1]},#{match[2]}"
    end
  end

  depends_on arch: :arm64
  depends_on macos: ">= :tahoe"

  app "NameChanger.app"
  binary "#{appdir}/NameChanger.app/Contents/MacOS/namechanger"

  zap trash: [
    "~/Library/Application Support/com.coderscantina.namechanger",
    "~/Library/Caches/com.coderscantina.namechanger",
    "~/Library/Preferences/com.coderscantina.namechanger.plist",
    "~/Library/Saved Application State/com.coderscantina.namechanger.savedState",
  ]
end
