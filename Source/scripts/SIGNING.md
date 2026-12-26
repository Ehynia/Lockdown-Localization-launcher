# Signing the Windows binaries
Run from a Visual Studio Developer PowerShell (Windows x64) with a valid code-signing certificate whose private key is available in CurrentUser\My. Do not share or commit private keys. Run:
```powershell
.\scripts\sign-release.ps1 -CertificateThumbprint <certificate thumbprint> -SignTool '<Windows SDK x64 path>\signtool.exe'
```
This compiles and signs the embedded PSO2 helper first, builds the launcher using that signed helper, signs the launcher, and verifies both with the Windows Authenticode policy. A trusted certificate, rather than a self-signed certificate, is needed for public Windows publisher trust.
The public GitHub Actions build provides a signed build-provenance attestation, not a Windows Authenticode signature. Verify the EXE with:
```powershell
gh attestation verify Lockdown_Localization.exe -R Ehynia/Lockdown-Localization-launcher
```
