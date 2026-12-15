[CmdletBinding()]
param(
    [string]$Studio = $env:DEVECO_HOME,
    [ValidateSet('debug','release')][string]$Mode = 'release',
    [switch]$Signed
)
$ErrorActionPreference = 'Stop'
if (!$Studio) {
    $local = Join-Path $PSScriptRoot 'deveco.local.txt'
    $Studio = if (Test-Path -LiteralPath $local) { (Get-Content -Raw -LiteralPath $local).Trim() } else { Join-Path $env:ProgramFiles 'Huawei\DevEco Studio' }
}
if (!(Test-Path -LiteralPath "$Studio\sdk\default\openharmony")) { throw 'Set DEVECO_HOME or supply -Studio with your DevEco Studio directory.' }
$root = (Resolve-Path "$PSScriptRoot\..").Path
$env:DEVECO_SDK_HOME = "$Studio\sdk"
$env:JAVA_HOME = "$Studio\jbr"
$env:NODE_HOME = "$Studio\tools\node"
$env:Path = "$env:NODE_HOME;$Studio\tools\ohpm\bin;$Studio\tools\hvigor\bin;$env:JAVA_HOME\bin;$env:Path"
$native = "$Studio\sdk\default\openharmony\native"
$clang = "$native\llvm\bin\clang.exe"
$lib = "$PSScriptRoot\harmony\entry\libs\arm64-v8a"
$dest = "$root\dist"
function Run([string]$exe, [string[]]$parameters) {
    & $exe @parameters
    if ($LASTEXITCODE -ne 0) { throw "$exe failed: $LASTEXITCODE" }
}
Push-Location $PSScriptRoot
try {
    Run 'python.exe' @('prepare.py','--harmony')
    Run 'wsl.exe' @('-e','bash','build-harmony-core.sh')
    New-Item -Type Directory -Path $lib,$dest -Force | Out-Null
    Run $clang @('--target=aarch64-linux-ohos',"--sysroot=$native\sysroot",'-fPIC','-shared','-Oz',
        '-Wl,-soname,librelay.so,-z,relro,-z,now,-z,noexecstack,-z,defs,--gc-sections,--exclude-libs,ALL,-s',
        'harmony\entry\src\main\cpp\relay.c',"$root\target\harmony\librelay_mobile_core.a",
        '-lace_napi.z','-ldl','-lm','-o',"$lib\librelay.so")
    Set-Location harmony
    # IDE signing writes machine-local material here. Never overwrite the user's settings.
    if (!(Test-Path build-profile.json5)) { Copy-Item build-profile.template.json5 build-profile.json5 }
    Run 'ohpm.bat' @('install')
    Run 'hvigorw.bat' @('--mode','module','-p','module=entry@default','-p','product=default','-p',"buildMode=$Mode",'assembleHap','--no-daemon')
    $out = 'entry\build\default\outputs\default'
    $kind = if ($Signed) { 'signed' } else { 'unsigned' }
    $hap = "$out\entry-default-$kind.hap"
    if (!(Test-Path $hap)) { throw "Missing $kind HAP in $out. For signed builds check the product signingConfig in DevEco Studio." }
    if ($Signed) {
        $unsigned = Get-Item "$out\entry-default-unsigned.hap"
        if ((Get-Item $hap).LastWriteTimeUtc -lt $unsigned.LastWriteTimeUtc) { throw 'Stale signed HAP.' }
        $verify = Join-Path $env:TEMP ([Guid]::NewGuid().ToString())
        New-Item -ItemType Directory -Path $verify | Out-Null
        try {
            Run 'java.exe' @('-jar',"$Studio\sdk\default\openharmony\toolchains\lib\hap-sign-tool.jar",
                'verify-app','-inFile',(Resolve-Path $hap).Path,'-outCertChain',"$verify\app.cer",'-outProfile',"$verify\app.p7b")
        } finally {
            foreach ($name in @('app.cer','app.p7b')) {
                $path = Join-Path $verify $name
                if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
            }
            Remove-Item -LiteralPath $verify
        }
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $hap).Path)
    try {
        foreach ($item in @('module.json','ets/modules.abc','libs/arm64-v8a/librelay.so')) {
            if (!$z.GetEntry($item)) { throw "Missing from HAP: $item" }
        }
        $reader = [IO.StreamReader]::new($z.GetEntry('module.json').Open())
        try { $manifest = $reader.ReadToEnd() | ConvertFrom-Json } finally { $reader.Dispose() }
        if ($manifest.app.buildMode -ne $Mode -or $manifest.app.bundleName -ne 'tech.wwupup.dshrelay') {
            throw 'Unexpected bundle or stale HAP; check the product configuration.'
        }
        $permissions = @($manifest.module.requestPermissions.name | Sort-Object)
        if (($permissions -join ',') -ne 'ohos.permission.CAMERA,ohos.permission.INTERNET') {
            throw 'Unexpected HAP permissions.'
        }
    } finally { $z.Dispose() }
    $file = "DSH-Relay-harmony-arm64-$Mode-$kind.hap"
    Copy-Item $hap "$dest\$file" -Force
    $hash = (Get-FileHash "$dest\$file" -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $file" | Set-Content "$dest\$file.sha256" -Encoding ascii
    Write-Host "$kind HAP: $dest\$file`nSHA256 $hash"
} finally { Pop-Location }
