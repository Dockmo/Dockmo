class Dockmo < Formula
  desc "Turn a phone or tablet into a touch dock for this computer"
  homepage "https://github.com/dockmo/dockmo"
  version "VERSION"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    url "https://github.com/dockmo/dockmo/releases/download/vVERSION/dockmo-VERSION-macos-universal.tar.gz"
    sha256 "SHA_MACOS_UNIVERSAL"
  end

  on_linux do
    on_intel do
      url "https://github.com/dockmo/dockmo/releases/download/vVERSION/dockmo-VERSION-linux-x64.tar.gz"
      sha256 "SHA_LINUX_X64"
    end
    on_arm do
      url "https://github.com/dockmo/dockmo/releases/download/vVERSION/dockmo-VERSION-linux-arm64.tar.gz"
      sha256 "SHA_LINUX_ARM64"
    end
  end

  def install
    bin.install "dockmo"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/dockmo --version")
  end
end
