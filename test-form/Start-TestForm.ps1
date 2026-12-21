param(
    [ValidateRange(1, 1440)]
    [int]$Minutes = 60
)

$ErrorActionPreference = 'Stop'
$address = [Net.IPAddress]::Loopback
$port = 8765
$page = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'index.html'))
$registration = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'register.html'))
$brand = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot '..\frontend\brand.png'))
$listener = [Net.Sockets.TcpListener]::new($address, $port)
$listener.Start()
$deadline = [DateTime]::UtcNow.AddMinutes($Minutes)
Write-Output "Aegis test form: http://127.0.0.1:$port/"

try {
    while ([DateTime]::UtcNow -lt $deadline) {
        if (!$listener.Pending()) {
            Start-Sleep -Milliseconds 120
            continue
        }
        $client = $listener.AcceptTcpClient()
        try {
            $client.ReceiveTimeout = 1000
            $client.SendTimeout = 1000
            $stream = $client.GetStream()
            $reader = [IO.StreamReader]::new($stream, [Text.Encoding]::ASCII, $false, 1024, $true)
            try {
                $request = $reader.ReadLine()
                for ($line = 0; $line -lt 64; $line++) {
                    if ([string]::IsNullOrEmpty($reader.ReadLine())) { break }
                }
            } finally {
                $reader.Dispose()
            }
            $status = '404 Not Found'
            $mediaType = 'text/html; charset=utf-8'
            $body = [byte[]]::new(0)
            if ($request -match '^(?:GET|HEAD) /(?:index\.html)? HTTP/1\.[01]$') {
                $status = '200 OK'
                $body = $page
            }
            if ($request -match '^(?:GET|HEAD) /register(?:\.html)? HTTP/1\.[01]$') {
                $status = '200 OK'
                $body = $registration
            }
            if ($request -match '^(?:GET|HEAD) /(?:brand\.png|favicon\.ico) HTTP/1\.[01]$') {
                $status = '200 OK'
                $body = $brand
                $mediaType = 'image/png'
            }
            $headers = @(
                "HTTP/1.1 $status"
                'Connection: close'
                "Content-Type: $mediaType"
                "Content-Length: $($body.Length)"
                'Cache-Control: no-store'
                "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'"
                ''
                ''
            ) -join "`r`n"
            $encoded = [Text.Encoding]::ASCII.GetBytes($headers)
            $stream.Write($encoded, 0, $encoded.Length)
            if ($request -notlike 'HEAD *' -and $body.Length -gt 0) {
                $stream.Write($body, 0, $body.Length)
            }
        } catch [IO.IOException] {
            # The browser may close an idle speculative connection.
        } finally {
            $client.Dispose()
        }
    }
} finally {
    $listener.Stop()
}
