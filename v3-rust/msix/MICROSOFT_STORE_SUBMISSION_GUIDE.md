# AVA v2.0.3 — Microsoft Store (MSIX) Submission Guide

## Step 1: Register on Microsoft Partner Center (Free)
1. Open **https://storedeveloper.microsoft.com** (important: always start at this URL for the free onboarding flow).
2. Choose:
   - **Company account (Free)** — recommended if publishing officially under **AGNAA Design Studio** or **AGNAA FOUNDATION** (requires domain email like `hello@agnaa.in` + official registration/MSME/trust/incorporation documents, 2–5 business days review).
   - **Individual account (Free)** — fastest option (Govt ID + selfie on mobile).
3. In **Partner Center → Apps and games → New product → MSIX or PWA app**, reserve the name: **`AVA - AGNAA Voice Agent`**.
4. Open **Product management → Product Identity** and copy your exact:
   - `Package/Identity/Name`
   - `Package/Identity/Publisher` (`CN=...`)
   - `Package/Properties/PublisherDisplayName`

## Step 2: Build the `.msix` Package
1. Install the official Windows 10/11 SDK on a Windows PC (gives you `makeappx.exe`):
   ```powershell
   winget install Microsoft.WindowsSDK.10.0.22621
   ```
2. Run the MSIX builder from `d:\OPEN AI WHISPER\v3-rust\msix`:
   ```powershell
   .\Build-Msix.ps1 -IdentityName "YOUR_IDENTITY_NAME" -PublisherCN "CN=YOUR_PUBLISHER_GUID" -PublisherDisplay "YOUR_PUBLISHER_NAME"
   ```
3. Output: `AVA_2.0.3.0_x64.msix` (~466 MB compressed, well under Microsoft Store's 25 GB MSIX limit).
   - Note: You do **NOT** need to buy a code-signing certificate for Store upload — Microsoft automatically signs the `.msix` after certification, removing all Smart App Control warnings.

## Step 3: Store Listing Copy (Ready to Paste)
- **Category:** Productivity
- **Price:** Free (no in-app Microsoft Store billing; optional third-party UPI/Razorpay support — note in Partner Center under *In-product purchase / third-party commerce* per Policy 10.8.2)
- **Privacy Policy URL:** Upload a short page at `https://agnaa.in/privacy` stating:
  *"AVA - AGNAA Voice Agent processes all audio and voice transcription 100% locally on your Windows device. Audio recordings and transcripts are never uploaded to external servers. Local dictation history and lifetime word/time statistics are stored exclusively on your device under %APPDATA%."*
- **Search Keywords (max 7 per Policy 10.1.3):**
  1. `offline voice to text`
  2. `speech to text`
  3. `local dictation`
  4. `voice typing`
  5. `offline dictation`
  6. `ai voice agent`
  7. `transcription`
- **Short Description:**
  *"Speak naturally. Type 3x faster — 100% offline on your Windows PC. Zero cloud, zero subscription, pure native Rust speed with real-time A-V-A voice motion, smart formatting, read-aloud, and Day-1 Markdown journals."*
- **Notes for Certification Reviewers:**
  - Press & hold `Ctrl + Win` anywhere to dictate into any focused text box (`Ctrl + Shift + Space` for hands-free live typing, `Ctrl + Space` to read highlighted text aloud).
  - Requires a working microphone (`microphone` capability).
  - Optional third-party voluntary support link/UPI QR in Support tab is strictly optional; Microsoft is not the fundraiser or sponsor. No login or account is required.
