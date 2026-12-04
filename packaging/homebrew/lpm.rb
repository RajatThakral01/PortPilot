# Homebrew formula (template; rendered by scripts/render-packages.sh and
# committed to your tap repo, e.g. github.com/YOUR_ORG/homebrew-tools).
class Lpm < Formula
  desc "Run local projects without port clashes; see or kill what holds a port"
  homepage "{{HOMEPAGE}}"
  version "{{VERSION}}"
  license "MIT"

  on_macos do
    on_arm do
      url "{{BASE}}/lpm-aarch64-apple-darwin.tar.gz"
      sha256 "{{SHA:aarch64-apple-darwin}}"
    end
    on_intel do
      url "{{BASE}}/lpm-x86_64-apple-darwin.tar.gz"
      sha256 "{{SHA:x86_64-apple-darwin}}"
    end
  end

  on_linux do
    on_arm do
      url "{{BASE}}/lpm-aarch64-unknown-linux-musl.tar.gz"
      sha256 "{{SHA:aarch64-unknown-linux-musl}}"
    end
    on_intel do
      url "{{BASE}}/lpm-x86_64-unknown-linux-musl.tar.gz"
      sha256 "{{SHA:x86_64-unknown-linux-musl}}"
    end
  end

  def install
    bin.install "lpm"
  end

  # Optional: `brew services start lpm` keeps the PortPilot service running at login.
  service do
    run [opt_bin/"lpm", "serve"]
    keep_alive true
    log_path var/"log/lpm.log"
    error_log_path var/"log/lpm.log"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/lpm --version")
  end
end
