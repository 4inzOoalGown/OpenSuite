$ErrorActionPreference = 'Stop'
$cert = New-SelfSignedCertificate -Type CodeSigningCert -CertStoreLocation Cert:\CurrentUser\My -Subject 'CN=OpenHub CI Test' -NotAfter (Get-Date).AddDays(1)
$dir = Join-Path $env:RUNNER_TEMP 'test-signing'
New-Item -ItemType Directory -Force $dir | Out-Null
$exe = Join-Path $dir 'signed-test.exe'
Copy-Item (Get-ChildItem incubator/openhub/target/release -Filter '*-app.exe' | Select-Object -First 1).FullName $exe
$r = Set-AuthenticodeSignature -FilePath $exe -Certificate $cert -HashAlgorithm SHA256
Write-Output "signed with a throw-away certificate (thumbprint $($cert.Thumbprint)): $($r.Status)"
$root = [System.Security.Cryptography.X509Certificates.X509Store]::new('Root', 'LocalMachine')
try {
  $env:OPENHUB_TEST_SIGNED_EXE = $exe
  Push-Location incubator/openhub
  cargo test --locked -p openhub-core --test windows a_throwaway_test_certificate_is_checked -- --nocapture
  if ($LASTEXITCODE) { throw 'untrusted test certificate check failed' }
  $root.Open('ReadWrite')
  $root.Add([System.Security.Cryptography.X509Certificates.X509Certificate2]::new($cert.RawData))
  $env:OPENHUB_TEST_SIGNED_TRUSTED = '1'
  cargo test --locked -p openhub-core --test windows a_throwaway_test_certificate_is_checked -- --nocapture
  if ($LASTEXITCODE) { throw 'trusted test certificate check failed' }
} finally {
  Pop-Location
  try { $root.Open('ReadWrite'); $root.Remove([System.Security.Cryptography.X509Certificates.X509Certificate2]::new($cert.RawData)); $root.Close() } catch { Write-Output "root cleanup: $_" }
  Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -DeleteKey -ErrorAction SilentlyContinue
  Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
  Write-Output 'throw-away certificate removed from the stores'
}
