param([switch]$Disconnect)

$ErrorActionPreference = 'Stop'
$hostName = 'app.aegis.vault'
$manifestPath = Join-Path $PSScriptRoot 'aegis-native-host.json'
$legacyManifestPath = Join-Path $PSScriptRoot 'Browser-Native-Host.json'
$registryPaths = @(
    "Software\Google\Chrome\NativeMessagingHosts\$hostName",
    "Software\Microsoft\Edge\NativeMessagingHosts\$hostName",
    "Software\Chromium\NativeMessagingHosts\$hostName"
)
$registry = [Microsoft.Win32.Registry]::CurrentUser

if ($Disconnect) {
    foreach ($registryPath in $registryPaths) {
        $key = $registry.OpenSubKey($registryPath)
        if ($key) {
            try { $registeredPath = $key.GetValue('') }
            finally { $key.Dispose() }
            if ($registeredPath -ne $manifestPath -and $registeredPath -ne $legacyManifestPath) {
                throw "This Aegis host ($registryPath) is registered from another folder."
            }
            $registry.DeleteSubKey($registryPath)
        }
    }
    if (Test-Path -LiteralPath $manifestPath -PathType Leaf) {
        Remove-Item -LiteralPath $manifestPath
    }
    Write-Output 'Aegis native host disconnected from all Chromium browsers.'
    exit
}

$executable = Join-Path $PSScriptRoot 'aegis.exe'
if (!(Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw 'Place aegis.exe next to Connect-Browser.ps1.'
}
$manifest = [ordered]@{
    name = $hostName
    description = 'Aegis local password vault'
    path = $executable
    type = 'stdio'
    allowed_origins = @('chrome-extension://kchkjbbgodbnlmgfjjcbbjeofnihgkhj/')
} | ConvertTo-Json
[IO.File]::WriteAllText($manifestPath, $manifest, [Text.UTF8Encoding]::new($false))
foreach ($registryPath in $registryPaths) {
    $key = $registry.CreateSubKey($registryPath)
    try { $key.SetValue('', $manifestPath, [Microsoft.Win32.RegistryValueKind]::String) }
    finally { $key.Dispose() }
}
Write-Output 'Aegis native host registered for Chromium browsers (Chrome, Edge, Brave, Vivaldi, Opera, Chromium).'
Write-Output 'Load the extension folder in your browser extensions page (e.g. chrome://extensions).'
