param([Parameter(Mandatory = $true)][ValidateSet('tesseract')][string]$Dep)
$ErrorActionPreference = 'Stop'

if ($Dep -eq 'tesseract') {
  choco install tesseract -y --no-progress
  if ($LASTEXITCODE -ne 0) { throw "choco install tesseract failed ($LASTEXITCODE)" }
  $dir = 'C:\Program Files\Tesseract-OCR'
  if (-not (Test-Path "$dir\tesseract.exe")) { throw "tesseract.exe not found in $dir" }
  Add-Content $env:GITHUB_PATH $dir
  $data = @{
    'deu' = '19d219bbb6672c869d20a9636c6816a81eb9a71796cb93ebe0cb1530e2cdb22d'
    'eng' = '7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2'
  }
  foreach ($l in $data.Keys) {
    $target = "$dir\tessdata\$l.traineddata"
    if (Test-Path $target) { "$l.traineddata present: $((Get-FileHash $target -Algorithm SHA256).Hash)"; continue }
    $tmp = Join-Path $env:RUNNER_TEMP "$l.traineddata"
    Invoke-WebRequest "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/4.1.0/$l.traineddata" -OutFile $tmp
    $h = (Get-FileHash $tmp -Algorithm SHA256).Hash.ToLower()
    if ($h -ne $data[$l]) { throw "$l.traineddata SHA-256 $h does not match $($data[$l])" }
    Copy-Item $tmp $target
    "$l.traineddata installed ($h)"
  }
  & "$dir\tesseract.exe" --version
  & "$dir\tesseract.exe" --list-langs
}
