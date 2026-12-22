param([string]$Cache = (Join-Path $PSScriptRoot '.runtime-cache'))
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $Cache | Out-Null
$Cache = (Resolve-Path $Cache).Path

function Get-VerifiedRuntimeFile([string]$Name, [string]$Url, [string]$Sha256) {
    $file = Join-Path $Cache $Name
    if (!(Test-Path -LiteralPath $file)) {
        & $curl --fail --location --proto '=https' --retry 3 --output "$file.part" $Url
        if ($LASTEXITCODE) { throw "Download failed for $Name" }
        if ((Get-FileHash "$file.part").Hash -ne $Sha256) { throw "Invalid SHA-256 for $Name" }
        Move-Item -LiteralPath "$file.part" -Destination $file
    }
    if ((Get-FileHash $file).Hash -ne $Sha256) { throw "Invalid cached file $file" }
}

# Use the copies that ship with Windows. A GNU tar earlier on PATH cannot read zip files.
$tar = Join-Path $env:SystemRoot 'System32\tar.exe'
$curl = Join-Path $env:SystemRoot 'System32\curl.exe'
Get-Command gcc.exe,$tar,$curl -ErrorAction Stop | Out-Null
Get-VerifiedRuntimeFile 'whisper.zip' 'https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip' 'ECCA07B277D943E9B9F4712856A144B857271A6B333104E511E1988E80DB582B'
Get-VerifiedRuntimeFile 'gpu.zip' 'https://api.nuget.org/v3-flatcontainer/whisper.net.runtime.vulkan/1.9.6/whisper.net.runtime.vulkan.1.9.6.nupkg' 'D2FCB589269D1A70AE164F1402ADBA977AAD3504579DFB50FE993674527BE11E'
Get-VerifiedRuntimeFile 'ort.zip' 'https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/1.22.0/microsoft.ml.onnxruntime.1.22.0.nupkg' 'D571E63A2329BAACB713F441E65AD75284DE354DB6E1AC435FE4BEBBB417986A'
Get-VerifiedRuntimeFile 'tiny.bin' 'https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin' '921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f'
Get-VerifiedRuntimeFile 'silero.onnx' 'https://raw.githubusercontent.com/snakers4/silero-vad/v5.1.2/src/silero_vad/data/silero_vad.onnx' '2623A2953F6FF3D2C1E61740C6CDB7168133479B267DFEF114A4A3CC5BDD788F'

Push-Location (Join-Path $PSScriptRoot 'src-tauri')
try {
    New-Item -ItemType Directory -Force -Path resources/vulkan | Out-Null
    & $tar -xf "$Cache/whisper.zip" -C $Cache Release
    if ($LASTEXITCODE) { throw 'Whisper extraction failed' }
    & $tar -xf "$Cache/gpu.zip" -C $Cache build/win-x64
    if ($LASTEXITCODE) { throw 'Vulkan extraction failed' }
    & $tar -xf "$Cache/ort.zip" -C $Cache runtimes/win-x64/native/onnxruntime.dll
    if ($LASTEXITCODE) { throw 'ONNX extraction failed' }
    Copy-Item "$Cache/Release/ggml*.dll","$Cache/Release/whisper.dll","$Cache/Release/whisper-cli.exe","$Cache/tiny.bin","$Cache/silero.onnx","$Cache/runtimes/win-x64/native/onnxruntime.dll" resources
    Copy-Item "$Cache/build/win-x64/*.dll" resources/vulkan
    gcc.exe -O3 native/worker.c resources/whisper.dll resources/ggml.dll -o resources/riko-worker.exe
    if ($LASTEXITCODE) { throw 'CPU worker build failed' }
    gcc.exe -O3 native/gpu.c resources/vulkan/whisper.dll resources/vulkan/ggml-whisper.dll resources/vulkan/ggml-base-whisper.dll -o resources/vulkan/riko-worker.exe
    if ($LASTEXITCODE) { throw 'Vulkan worker build failed' }
} finally {
    Pop-Location
}
