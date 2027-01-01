<#
.SYNOPSIS
Builds a new Patchwork installer from new commits and publishes a GitHub release.

.DESCRIPTION
Commit your changes on `main`, then run this script. It:
  1. checks the repository (clean working tree, main branch, in sync with origin);
  2. picks the next version from the latest v* tag and Cargo.toml (-Bump or -Version);
  3. updates Cargo.toml and Cargo.lock, runs the unit tests and scripts\package.ps1;
  4. commits the version bump as "Release vX.Y.Z" and creates the tag vX.Y.Z;
  5. pushes main and the tag to origin;
  6. creates (or updates) the GitHub release with a change summary built from the
     commit subjects since the previous tag, and uploads dist\Patchwork-Setup-X.Y.Z.exe.

.PARAMETER Version
Exact version to release (for example 0.2.0). Without it the script bumps the version.

.PARAMETER Bump
Which part to bump when Version is not given: patch (default), minor or major.

.PARAMETER DryRun
Show the next version, tag and release notes and exit without changing anything.

.PARAMETER Resume
Continue a release whose version commit and tag already exist at HEAD (for example
after a failed push or upload). Rebuilds the installer and publishes the release again.

.PARAMETER SkipTests
Skip `cargo test --lib` before building the installer.

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1

.EXAMPLE
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1 -DryRun

.NOTES
Needs: git and cargo on PATH (see docs\BUILD.md), Inno Setup 6 for scripts\package.ps1,
push access to origin, and a GitHub token with permission to publish releases. The token
is read from GITHUB_TOKEN or GH_TOKEN, or from the Git credential helper for github.com.
#>
[CmdletBinding()]
param(
    [string]$Version = '',
    [ValidateSet('patch', 'minor', 'major')]
    [string]$Bump = 'patch',
    [switch]$DryRun,
    [switch]$Resume,
    [switch]$SkipTests
)

$ErrorActionPreference = 'Stop'

$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:GitHubApi = 'https://api.github.com'
$script:GhHeaders = $null

function Write-Step([string]$Message) {
    Write-Host ''
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Write-Info([string]$Message) {
    Write-Host "    $Message"
}

function Fail([string]$Message) {
    Write-Host ''
    Write-Host "Error: $Message" -ForegroundColor Red
    exit 1
}

# Runs git in the repository root and returns its output lines and exit code.
function Invoke-Git {
    param([string[]]$GitArgs)
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $raw = & git -C $script:RepoRoot @GitArgs 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $old
    }
    $lines = @()
    if ($null -ne $raw) {
        $lines = @($raw | ForEach-Object { "$_" })
    }
    return [pscustomobject]@{ Output = $lines; Code = $code }
}

function Test-SemVer([string]$Value) {
    return ($Value -match '^\d+\.\d+\.\d+$')
}

function Get-BumpedVersion([string]$Base, [string]$Kind) {
    $parts = $Base.Split('.')
    $major = [int]$parts[0]
    $minor = [int]$parts[1]
    $patch = [int]$parts[2]
    switch ($Kind) {
        'major' { $major++; $minor = 0; $patch = 0 }
        'minor' { $minor++; $patch = 0 }
        default { $patch++ }
    }
    return ('{0}.{1}.{2}' -f $major, $minor, $patch)
}

function Get-CargoVersion([string]$TomlPath) {
    $text = [System.IO.File]::ReadAllText($TomlPath)
    $m = [regex]::Match($text, '(?m)^version\s*=\s*"([^"]+)"')
    if (-not $m.Success) {
        throw "Could not find the package version in $TomlPath"
    }
    return $m.Groups[1].Value
}

# Writes the new version to Cargo.toml ([package]) and the patchwork entry in Cargo.lock.
function Update-CargoVersionFiles {
    param(
        [string]$TomlPath,
        [string]$LockPath,
        [string]$NewVersion
    )
    $utf8 = New-Object System.Text.UTF8Encoding($false)

    $toml = [System.IO.File]::ReadAllText($TomlPath)
    $tomlRx = New-Object System.Text.RegularExpressions.Regex('(?m)^version\s*=\s*"[^"]+"')
    if ($tomlRx.Matches($toml).Count -lt 1) {
        throw 'Could not find the package version in Cargo.toml.'
    }
    $tomlNew = $tomlRx.Replace($toml, ('version = "' + $NewVersion + '"'), 1)

    $lock = [System.IO.File]::ReadAllText($LockPath)
    $lockRx = New-Object System.Text.RegularExpressions.Regex('(?m)(^\[\[package\]\]\r?\nname = "patchwork"\r?\nversion = ")[^"]+(")')
    if ($lockRx.Matches($lock).Count -ne 1) {
        throw 'Could not find exactly one patchwork package entry in Cargo.lock.'
    }
    $lockNew = $lockRx.Replace($lock, ('${1}' + $NewVersion + '${2}'), 1)

    [System.IO.File]::WriteAllText($TomlPath, $tomlNew, $utf8)
    [System.IO.File]::WriteAllText($LockPath, $lockNew, $utf8)
}

# Returns version tags (vX.Y.Z) reachable from HEAD, highest version first.
function Get-ReleaseTags {
    $res = Invoke-Git -GitArgs @('tag', '--list', 'v*', '--merged', 'HEAD')
    if ($res.Code -ne 0) {
        return @()
    }
    $tags = @()
    foreach ($line in $res.Output) {
        $t = $line.Trim()
        if ($t -match '^v(\d+\.\d+\.\d+)$') {
            $tags += [pscustomobject]@{ Tag = $t; Version = [version]$Matches[1] }
        }
    }
    return @($tags | Sort-Object Version -Descending)
}

function Get-RemoteRepo {
    $res = Invoke-Git -GitArgs @('remote', 'get-url', 'origin')
    if ($res.Code -ne 0 -or $res.Output.Count -eq 0) {
        throw "No git remote named 'origin' was found."
    }
    $url = ($res.Output | Select-Object -First 1).Trim()
    if ($url -match 'github\.com(?::\d+)?[:/]([^/]+)/([^/]+?)(?:\.git)?/?$') {
        return [pscustomobject]@{ Owner = $Matches[1]; Repo = $Matches[2] }
    }
    throw "origin is not a GitHub URL ($url), so the release cannot be published with the GitHub API."
}

function Get-GitHubToken {
    if (-not [string]::IsNullOrWhiteSpace($env:GITHUB_TOKEN)) {
        return $env:GITHUB_TOKEN.Trim()
    }
    if (-not [string]::IsNullOrWhiteSpace($env:GH_TOKEN)) {
        return $env:GH_TOKEN.Trim()
    }
    $old = $ErrorActionPreference
    $oldPrompt = $env:GIT_TERMINAL_PROMPT
    $oldGcm = $env:GCM_INTERACTIVE
    $ErrorActionPreference = 'Continue'
    try {
        # Never let the credential helper open an interactive prompt from this script.
        $env:GIT_TERMINAL_PROMPT = '0'
        $env:GCM_INTERACTIVE = 'never'
        $lines = @('protocol=https', 'host=github.com', '', '') | & git credential fill 2>$null
        $code = $LASTEXITCODE
    } catch {
        $lines = @()
        $code = 1
    } finally {
        if ($null -eq $oldPrompt) { Remove-Item Env:\GIT_TERMINAL_PROMPT -ErrorAction SilentlyContinue } else { $env:GIT_TERMINAL_PROMPT = $oldPrompt }
        if ($null -eq $oldGcm) { Remove-Item Env:\GCM_INTERACTIVE -ErrorAction SilentlyContinue } else { $env:GCM_INTERACTIVE = $oldGcm }
        $ErrorActionPreference = $old
    }
    if ($code -eq 0) {
        foreach ($line in @($lines)) {
            if ($line -like 'password=*') {
                return $line.Substring(9).Trim()
            }
        }
    }
    return $null
}

# Commit subjects in a range, oldest first, as objects with full Sha and Subject.
function Get-ReleaseCommits {
    param([string]$FromTag)
    if ($FromTag) {
        $range = '{0}..HEAD' -f $FromTag
    } else {
        $range = 'HEAD'
    }
    $res = Invoke-Git -GitArgs @('log', $range, '--no-merges', '--reverse', '--pretty=format:%H%x09%s')
    if ($res.Code -ne 0) {
        throw ('Could not read git history: ' + ($res.Output -join ' '))
    }
    $commits = @()
    foreach ($line in $res.Output) {
        if (-not $line.Trim()) { continue }
        $parts = $line -split "`t", 2
        if ($parts.Count -lt 2) { continue }
        $subject = $parts[1].Trim()
        # The version bump commit made by this script is not a user-visible change.
        if ($subject -match '^Release v\d+\.\d+\.\d+$') { continue }
        $commits += [pscustomobject]@{ Sha = $parts[0].Trim(); Subject = $subject }
    }
    return $commits
}

# Builds the Markdown release body. Commits with a conventional prefix are grouped into
# Features and Fixes; all other commits are listed under Other changes.
function New-ReleaseNotes {
    param(
        [string]$Owner,
        [string]$Repo,
        [string]$ReleaseVersion,
        [string]$PreviousTag,
        [object[]]$Commits,
        [string]$AssetName,
        [string]$AssetSha256 = '',
        [long]$AssetSize = 0
    )
    $baseUrl = 'https://github.com/{0}/{1}' -f $Owner, $Repo
    $features = @()
    $fixes = @()
    $other = @()
    foreach ($c in @($Commits)) {
        $subject = [string]$c.Subject
        $text = $subject
        $bucket = 'other'
        $m = [regex]::Match($subject, '^(?i)(feat|feature)(\([^)]*\))?!?:\s*(.+)$')
        if ($m.Success) {
            $bucket = 'feature'
            $text = $m.Groups[3].Value.Trim()
        } else {
            $m = [regex]::Match($subject, '^(?i)(fix|bugfix)(\([^)]*\))?!?:\s*(.+)$')
            if ($m.Success) {
                $bucket = 'fix'
                $text = $m.Groups[3].Value.Trim()
            }
        }
        $sha = [string]$c.Sha
        $short = $sha
        if ($short.Length -gt 7) { $short = $short.Substring(0, 7) }
        $link = '[{0}]({1}/commit/{2})' -f $short, $baseUrl, $sha
        $line = '- {0} ({1})' -f $text, $link
        switch ($bucket) {
            'feature' { $features += $line }
            'fix' { $fixes += $line }
            default { $other += $line }
        }
    }

    $lines = New-Object System.Collections.ArrayList
    [void]$lines.Add("## What's changed")
    [void]$lines.Add('')
    $hasGroups = ($features.Count -gt 0 -or $fixes.Count -gt 0)
    if ($features.Count -gt 0) {
        [void]$lines.Add('### Features')
        [void]$lines.Add('')
        foreach ($l in $features) { [void]$lines.Add($l) }
        [void]$lines.Add('')
    }
    if ($fixes.Count -gt 0) {
        [void]$lines.Add('### Fixes')
        [void]$lines.Add('')
        foreach ($l in $fixes) { [void]$lines.Add($l) }
        [void]$lines.Add('')
    }
    if ($other.Count -gt 0) {
        if ($hasGroups) {
            [void]$lines.Add('### Other changes')
            [void]$lines.Add('')
        }
        foreach ($l in $other) { [void]$lines.Add($l) }
        [void]$lines.Add('')
    }
    if ($features.Count -eq 0 -and $fixes.Count -eq 0 -and $other.Count -eq 0) {
        [void]$lines.Add('- No commit subjects were found for this release.')
        [void]$lines.Add('')
    }
    if ($PreviousTag) {
        [void]$lines.Add(('**Full changelog:** {0}/compare/{1}...v{2}' -f $baseUrl, $PreviousTag, $ReleaseVersion))
        [void]$lines.Add('')
    }
    [void]$lines.Add('## Installer')
    [void]$lines.Add('')
    if ($AssetSha256) {
        [void]$lines.Add(('**{0}** for Windows 10 and 11 (x64). Per-user install, no administrator rights needed.' -f $AssetName))
        [void]$lines.Add('')
        [void]$lines.Add('- SHA-256: `' + $AssetSha256 + '`')
        if ($AssetSize -gt 0) {
            [void]$lines.Add(('- Size: {0} bytes' -f $AssetSize))
        }
    } else {
        [void]$lines.Add(('**{0}** will be built and uploaded to this release.' -f $AssetName))
    }
    return ($lines -join "`n")
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant()
}

function Invoke-GitHubApi {
    param(
        [string]$Method,
        [string]$Uri,
        $JsonBody = $null,
        [byte[]]$BodyBytes = $null,
        [string]$ContentType = 'application/json',
        [int]$TimeoutSec = 120
    )
    $params = @{
        Method = $Method
        Uri = $Uri
        Headers = $script:GhHeaders
        ErrorAction = 'Stop'
        TimeoutSec = $TimeoutSec
    }
    if ($null -ne $JsonBody) {
        $json = $JsonBody | ConvertTo-Json -Depth 10
        $params['Body'] = [System.Text.Encoding]::UTF8.GetBytes($json)
        $params['ContentType'] = 'application/json; charset=utf-8'
    } elseif ($null -ne $BodyBytes) {
        $params['Body'] = $BodyBytes
        $params['ContentType'] = $ContentType
    }
    return Invoke-RestMethod @params
}

function Get-ApiErrorInfo {
    param($ErrorRecord)
    $status = 0
    $message = $ErrorRecord.Exception.Message
    try {
        $resp = $ErrorRecord.Exception.Response
        if ($null -ne $resp) {
            $status = [int]$resp.StatusCode
            if ($ErrorRecord.ErrorDetails -and $ErrorRecord.ErrorDetails.Message) {
                $message = $ErrorRecord.ErrorDetails.Message
            } else {
                $stream = $resp.GetResponseStream()
                if ($null -ne $stream) {
                    $reader = New-Object System.IO.StreamReader($stream)
                    $text = $reader.ReadToEnd()
                    if ($text) { $message = $text }
                }
            }
        }
    } catch {
    }
    return [pscustomobject]@{ Status = $status; Message = $message }
}

function Get-GitHubReleaseByTag {
    param([string]$Owner, [string]$Repo, [string]$Tag)
    $uri = '{0}/repos/{1}/{2}/releases/tags/{3}' -f $script:GitHubApi, $Owner, $Repo, [uri]::EscapeDataString($Tag)
    try {
        return Invoke-GitHubApi -Method 'Get' -Uri $uri
    } catch {
        $info = Get-ApiErrorInfo $_
        if ($info.Status -ne 404) {
            throw
        }
    }
    # The tags endpoint omits draft releases; list releases so an existing draft for this tag is found.
    $listUri = '{0}/repos/{1}/{2}/releases?per_page=100' -f $script:GitHubApi, $Owner, $Repo
    try {
        $releases = @(Invoke-GitHubApi -Method 'Get' -Uri $listUri)
    } catch {
        $info = Get-ApiErrorInfo $_
        if ($info.Status -eq 404) {
            return $null
        }
        throw
    }
    foreach ($r in $releases) {
        if ($null -ne $r -and $r.tag_name -eq $Tag) {
            return $r
        }
    }
    return $null
}

# Creates or updates the release for the tag and uploads the installer asset.
# A new release starts as a draft and is published only after the asset is uploaded.
# Safe to call again: an existing asset with the same name is replaced.
function Publish-GitHubRelease {
    param(
        [string]$Owner,
        [string]$Repo,
        [string]$Tag,
        [string]$ReleaseVersion,
        [string]$CommitSha,
        [string]$Body,
        [string]$AssetPath
    )
    $assetName = Split-Path -Leaf $AssetPath
    if (-not (Test-Path -LiteralPath $AssetPath -PathType Leaf)) {
        throw "Installer not found: $AssetPath"
    }
    $release = Get-GitHubReleaseByTag -Owner $Owner -Repo $Repo -Tag $Tag
    $releaseName = 'Patchwork v{0}' -f $ReleaseVersion
    $releasesBase = '{0}/repos/{1}/{2}/releases' -f $script:GitHubApi, $Owner, $Repo
    if ($null -eq $release) {
        $createPayload = [ordered]@{
            tag_name = $Tag
            target_commitish = $CommitSha
            name = $releaseName
            body = $Body
            draft = $true
            prerelease = $false
        }
        $release = Invoke-GitHubApi -Method 'Post' -Uri $releasesBase -JsonBody $createPayload
    } else {
        $editPayload = [ordered]@{
            name = $releaseName
            body = $Body
            prerelease = $false
        }
        if ($release.draft) { $editPayload['draft'] = $true }
        $release = Invoke-GitHubApi -Method 'Patch' -Uri ('{0}/{1}' -f $releasesBase, $release.id) -JsonBody $editPayload
    }

    foreach ($asset in @($release.assets)) {
        if ($null -ne $asset -and $asset.name -eq $assetName) {
            $deleteUri = '{0}/repos/{1}/{2}/releases/assets/{3}' -f $script:GitHubApi, $Owner, $Repo, $asset.id
            [void](Invoke-GitHubApi -Method 'Delete' -Uri $deleteUri)
        }
    }

    $uploadUrl = ([string]$release.upload_url) -replace '\{\?[^}]*\}$', ''
    $uploadUri = '{0}?name={1}' -f $uploadUrl, [uri]::EscapeDataString($assetName)
    $bytes = [System.IO.File]::ReadAllBytes($AssetPath)
    $uploaded = Invoke-GitHubApi -Method 'Post' -Uri $uploadUri -BodyBytes $bytes -ContentType 'application/vnd.microsoft.portable-executable' -TimeoutSec 600
    if ($null -eq $uploaded -or $uploaded.name -ne $assetName) {
        throw 'GitHub did not confirm the uploaded installer.'
    }

    # Publish only after the installer exists; make it the latest release on every run.
    $publishPayload = [ordered]@{
        name = $releaseName
        body = $Body
        draft = $false
        prerelease = $false
        make_latest = 'true'
    }
    [void](Invoke-GitHubApi -Method 'Patch' -Uri ('{0}/{1}' -f $releasesBase, $release.id) -JsonBody $publishPayload)

    $check = Get-GitHubReleaseByTag -Owner $Owner -Repo $Repo -Tag $Tag
    $found = @($check.assets | Where-Object { $_.name -eq $assetName }) | Select-Object -First 1
    if ($null -eq $found -or $found.state -ne 'uploaded' -or $check.draft) {
        throw 'The uploaded installer was not found on the published release afterwards.'
    }
    return [pscustomobject]@{ Release = $check; Asset = $found; Url = $check.html_url }
}

function Invoke-Release {
    param(
        [string]$Version = '',
        [string]$Bump = 'patch',
        [switch]$DryRun,
        [switch]$Resume,
        [switch]$SkipTests
    )
    Push-Location $script:RepoRoot
    try {
        if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
            Fail 'git was not found on PATH. Install Git for Windows and try again.'
        }

        Write-Step 'Checking repository'
        $inside = Invoke-Git -GitArgs @('rev-parse', '--is-inside-work-tree')
        if ($inside.Code -ne 0 -or ($inside.Output -join '') -ne 'true') {
            Fail 'This script must run inside the Patchwork git repository.'
        }
        $status = Invoke-Git -GitArgs @('status', '--porcelain')
        $isDirty = (@($status.Output | Where-Object { $_.Trim() -ne '' }).Count -gt 0)
        if ($isDirty -and -not $DryRun) {
            Fail 'You have uncommitted changes. Commit them first, then run this script again.'
        }
        $branchRes = Invoke-Git -GitArgs @('rev-parse', '--abbrev-ref', 'HEAD')
        $branch = ($branchRes.Output | Select-Object -First 1).Trim()
        if ($branch -ne 'main') {
            Fail "Releases must be cut from the 'main' branch (current branch: $branch)."
        }
        try {
            $remote = Get-RemoteRepo
        } catch {
            Fail $_.Exception.Message
        }
        if (-not $DryRun -and -not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            Fail 'cargo was not found on PATH. See docs\BUILD.md for the build setup.'
        }
        if (-not $DryRun) {
            $fetch = Invoke-Git -GitArgs @('fetch', 'origin', 'main')
            if ($fetch.Code -ne 0) {
                Fail ('git fetch origin main failed: ' + ($fetch.Output -join "`n"))
            }
            $behind = Invoke-Git -GitArgs @('rev-list', '--count', 'HEAD..origin/main')
            if ($behind.Code -eq 0 -and $behind.Output.Count -gt 0 -and [int]$behind.Output[0].Trim() -gt 0) {
                if ($Resume) {
                    Fail 'origin/main has commits that are not in your local main branch, so the release tag cannot be pushed. Sync main with origin, move the release tag to the new HEAD, then run -Resume again.'
                }
                Fail 'origin/main has commits that are not in your local main branch. Pull them first.'
            }
        }

        $tomlPath = Join-Path $script:RepoRoot 'Cargo.toml'
        $lockPath = Join-Path $script:RepoRoot 'Cargo.lock'
        $cargoVersion = Get-CargoVersion -TomlPath $tomlPath
        if (-not (Test-SemVer $cargoVersion)) {
            Fail "Cargo.toml has an invalid version: $cargoVersion"
        }
        $headRes = Invoke-Git -GitArgs @('rev-parse', 'HEAD')
        if ($headRes.Code -ne 0 -or $headRes.Output.Count -eq 0) {
            Fail 'The repository has no commits yet.'
        }
        $headSha = $headRes.Output[0].Trim()
        $tags = @(Get-ReleaseTags)
        $latest = $null
        if ($tags.Count -gt 0) { $latest = $tags[0] }
        $prevTag = $null
        if ($null -ne $latest) { $prevTag = $latest.Tag }

        if ($Resume) {
            $targetVersion = $Version
            if (-not $targetVersion) { $targetVersion = $cargoVersion }
            if (-not (Test-SemVer $targetVersion)) {
                Fail "Version must look like 1.2.3 (got '$targetVersion')."
            }
            $tag = 'v{0}' -f $targetVersion
            $tagCommit = Invoke-Git -GitArgs @('rev-list', '-n', '1', $tag)
            if ($tagCommit.Code -ne 0 -or $tagCommit.Output.Count -eq 0 -or $tagCommit.Output[0].Trim() -ne $headSha) {
                Fail "Cannot resume: HEAD is not tagged $tag. Check out the release commit or run without -Resume."
            }
            if ($cargoVersion -ne $targetVersion) {
                Fail "Cannot resume: Cargo.toml version ($cargoVersion) does not match $tag."
            }
            $prev = $tags | Where-Object { $_.Tag -ne $tag } | Select-Object -First 1
            if ($null -ne $prev) { $prevTag = $prev.Tag }
        } else {
            if ($null -ne $prevTag) {
                $countRes = Invoke-Git -GitArgs @('rev-list', '--count', ('{0}..HEAD' -f $prevTag))
                if ($countRes.Code -eq 0 -and $countRes.Output.Count -gt 0 -and [int]$countRes.Output[0].Trim() -le 0) {
                    Fail "No new commits since $prevTag. Commit your changes before running this script."
                }
            }
            if ($Version) {
                if (-not (Test-SemVer $Version)) {
                    Fail "Version must look like 1.2.3 (got '$Version')."
                }
                $targetVersion = $Version
            } elseif ($null -eq $latest) {
                $targetVersion = $cargoVersion
            } elseif ([version]$cargoVersion -gt [version]$latest.Version) {
                $targetVersion = $cargoVersion
            } else {
                $targetVersion = Get-BumpedVersion -Base $latest.Version.ToString() -Kind $Bump
            }
            if ($null -ne $latest -and [version]$targetVersion -le [version]$latest.Version) {
                Fail ("Version {0} must be higher than the latest tag {1}." -f $targetVersion, $latest.Tag)
            }
            $tag = 'v{0}' -f $targetVersion
            $localTag = Invoke-Git -GitArgs @('rev-parse', '-q', '--verify', ('refs/tags/{0}' -f $tag))
            if ($localTag.Code -eq 0) {
                Fail "Tag $tag already exists. Use -Resume to finish that release, or pick a new version with -Version."
            }
            if (-not $DryRun) {
                $remoteTag = Invoke-Git -GitArgs @('ls-remote', '--tags', 'origin', ('refs/tags/{0}' -f $tag))
                if ($remoteTag.Code -eq 0 -and @($remoteTag.Output | Where-Object { $_.Trim() -ne '' }).Count -gt 0) {
                    Fail "Tag $tag already exists on origin. Pick a new version with -Version."
                }
            }
        }

        $commits = @(Get-ReleaseCommits -FromTag $prevTag)
        $assetName = 'Patchwork-Setup-{0}.exe' -f $targetVersion
        $distDir = Join-Path $script:RepoRoot 'dist'
        $assetPath = Join-Path $distDir $assetName

        if ($DryRun) {
            $unknownNotes = New-ReleaseNotes -Owner $remote.Owner -Repo $remote.Repo -ReleaseVersion $targetVersion -PreviousTag $prevTag -Commits $commits -AssetName $assetName
            Write-Host ''
            if ($isDirty) {
                Write-Host 'Note: the working tree has uncommitted changes. Commit them before the real release run.' -ForegroundColor Yellow
            }
            if (-not $Resume -and $cargoVersion -eq $targetVersion) {
                Write-Host ("Cargo.toml already has version {0}; the tag would be placed on the current commit without a version bump commit." -f $targetVersion)
            }
            Write-Host ("Dry run: Patchwork v{0} (tag {1}) would be released from commit {2}" -f $targetVersion, $tag, $headSha.Substring(0, 7))
            Write-Host ("Repository: {0}/{1}" -f $remote.Owner, $remote.Repo)
            Write-Host ("Installer:  dist\{0}" -f $assetName)
            Write-Host ''
            Write-Host '----- Release notes preview -----'
            Write-Host $unknownNotes
            Write-Host '---------------------------------'
            Write-Host ''
            Write-Host 'Dry run: no files were changed and nothing was pushed or published.'
            return
        }

        Write-Step 'Checking GitHub access'
        $token = Get-GitHubToken
        if (-not $token) {
            Fail 'No GitHub token found. Set GITHUB_TOKEN (or GH_TOKEN), or sign in to GitHub with Git so the credential helper can provide it.'
        }
        $script:GhHeaders = @{
            Authorization = "Bearer $token"
            Accept = 'application/vnd.github+json'
            'X-GitHub-Api-Version' = '2022-11-28'
            'User-Agent' = 'Patchwork-Release-Script'
        }
        $repoApiUri = '{0}/repos/{1}/{2}' -f $script:GitHubApi, $remote.Owner, $remote.Repo
        try {
            [void](Invoke-GitHubApi -Method 'Get' -Uri $repoApiUri)
        } catch {
            $info = Get-ApiErrorInfo $_
            Fail ("Cannot access {0}/{1} on GitHub with the saved token (HTTP {2}): {3}" -f $remote.Owner, $remote.Repo, $info.Status, $info.Message)
        }
        if (-not $Resume) {
            $existing = Get-GitHubReleaseByTag -Owner $remote.Owner -Repo $remote.Repo -Tag $tag
            if ($null -ne $existing) {
                Fail "A GitHub release or draft for $tag already exists. Delete it, use -Resume to update it, or pick a new version."
            }
        }

        $needsVersionCommit = $false
        if (-not $Resume) {
            if ($cargoVersion -ne $targetVersion) {
                $needsVersionCommit = $true
                Write-Step ("Bumping version to {0} and building Patchwork v{0}" -f $targetVersion)
                Update-CargoVersionFiles -TomlPath $tomlPath -LockPath $lockPath -NewVersion $targetVersion
            } else {
                Write-Step ("Building Patchwork v{0} (Cargo.toml already has this version)" -f $targetVersion)
            }
        } else {
            Write-Step ("Rebuilding Patchwork v{0}" -f $targetVersion)
        }

        try {
            if (-not $SkipTests) {
                Write-Info 'Running unit tests (cargo test --lib)...'
                & cargo test --lib
                if ($LASTEXITCODE -ne 0) {
                    throw ("cargo test failed with exit code {0}." -f $LASTEXITCODE)
                }
            }
            Write-Info 'Building the release binary and installer (scripts\package.ps1)...'
            $packageScript = Join-Path $script:RepoRoot 'scripts\package.ps1'
            & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $packageScript
            if ($LASTEXITCODE -ne 0) {
                if ($LASTEXITCODE -eq 2) {
                    throw 'Inno Setup 6 was not found. Install it from https://jrsoftware.org/isdl.php and run the script again.'
                }
                throw ("scripts\package.ps1 failed with exit code {0}." -f $LASTEXITCODE)
            }
            if (-not (Test-Path -LiteralPath $assetPath -PathType Leaf)) {
                throw "The installer was not created at $assetPath."
            }
        } catch {
            if ($needsVersionCommit) {
                Write-Host ''
                Write-Host 'Build failed; restoring Cargo.toml and Cargo.lock.' -ForegroundColor Yellow
                [void](Invoke-Git -GitArgs @('checkout', '--', 'Cargo.toml', 'Cargo.lock'))
            }
            Fail $_.Exception.Message
        }

        $sha = Get-Sha256 -Path $assetPath
        $size = (Get-Item -LiteralPath $assetPath).Length
        $notes = New-ReleaseNotes -Owner $remote.Owner -Repo $remote.Repo -ReleaseVersion $targetVersion -PreviousTag $prevTag -Commits $commits -AssetName $assetName -AssetSha256 $sha -AssetSize $size
        $notesPath = Join-Path $distDir ('Release-Notes-v{0}.md' -f $targetVersion)
        [System.IO.File]::WriteAllText($notesPath, $notes + "`n", (New-Object System.Text.UTF8Encoding($false)))

        if (-not $Resume) {
            if ($needsVersionCommit) {
                Write-Step ("Committing the version bump and creating tag {0}" -f $tag)
                $add = Invoke-Git -GitArgs @('add', 'Cargo.toml', 'Cargo.lock')
                if ($add.Code -ne 0) {
                    Fail ('git add failed: ' + ($add.Output -join "`n"))
                }
                $commitRes = Invoke-Git -GitArgs @('commit', '-m', ('Release v{0}' -f $targetVersion))
                if ($commitRes.Code -ne 0) {
                    Write-Host ''
                    Write-Host 'Commit failed; restoring Cargo.toml and Cargo.lock.' -ForegroundColor Yellow
                    [void](Invoke-Git -GitArgs @('checkout', '--', 'Cargo.toml', 'Cargo.lock'))
                    Fail ('git commit failed: ' + ($commitRes.Output -join "`n"))
                }
                $headSha = ((Invoke-Git -GitArgs @('rev-parse', 'HEAD')).Output | Select-Object -First 1).Trim()
            } else {
                Write-Step ("Creating tag {0} at the current commit" -f $tag)
            }
            $tagRes = Invoke-Git -GitArgs @('tag', $tag)
            if ($tagRes.Code -ne 0) {
                $tagMsg = "git tag failed. The release commit (if any) is local; fix the error, create tag {0} at HEAD (git tag {0}) and run this script with -Resume." -f $tag
                Fail ($tagMsg + "`n" + ($tagRes.Output -join "`n"))
            }
        }

        Write-Step ("Pushing main and tag {0} to origin" -f $tag)
        $pushMain = Invoke-Git -GitArgs @('push', 'origin', 'main')
        if ($pushMain.Code -ne 0) {
            Fail ('git push origin main failed. The release commit/tag are local; fix the error and run this script with -Resume.' + "`n" + ($pushMain.Output -join "`n"))
        }
        $pushTag = Invoke-Git -GitArgs @('push', 'origin', $tag)
        if ($pushTag.Code -ne 0) {
            Fail ("git push origin $tag failed. The commit is pushed; fix the error and run this script with -Resume.`n" + ($pushTag.Output -join "`n"))
        }

        Write-Step ("Publishing GitHub release {0}" -f $tag)
        try {
            $published = Publish-GitHubRelease -Owner $remote.Owner -Repo $remote.Repo -Tag $tag -ReleaseVersion $targetVersion -CommitSha $headSha -Body $notes -AssetPath $assetPath
        } catch {
            $info = Get-ApiErrorInfo $_
            Write-Host ''
            Write-Host ("Error: publishing failed (HTTP {0}): {1}" -f $info.Status, $info.Message) -ForegroundColor Red
            Write-Host 'The commit and tag were pushed. Fix the problem (for example the token or network) and run:'
            Write-Host '  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\release.ps1 -Resume'
            exit 1
        }

        Write-Host ''
        Write-Host ("Released Patchwork v{0}" -f $targetVersion) -ForegroundColor Green
        Write-Host ("Release page: {0}" -f $published.Url)
        Write-Host ("Installer:    {0} ({1} bytes)" -f $assetPath, $size)
        Write-Host ("SHA-256:      {0}" -f $sha)
        Write-Host ("Tag:          {0} ({1})" -f $tag, $headSha)
        Write-Host ("Notes saved:  {0}" -f $notesPath)
    } finally {
        Pop-Location
    }
}

# Dot-sourcing the file only defines the functions (used by tests).
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-Release -Version $Version -Bump $Bump -DryRun:$DryRun -Resume:$Resume -SkipTests:$SkipTests
}
