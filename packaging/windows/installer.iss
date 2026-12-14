; Installer Windows. Pakai: iscc /DVersi=1.2.3 packaging\windows\installer.iss
; Namanya "Spotify Rust" supaya tidak menimpa pintasan Spotify yang resmi.
[Setup]
AppId={{7B0E3B0C-5C0B-4E0F-9C55-2F6B5A1D8E41}
AppName=Spotify Rust
AppVersion={#Versi}
AppPublisher=DzakaAl
DefaultDirName={autopf}\Spotify Rust
DisableProgramGroupPage=yes
; Dipasang untuk pengguna ini saja, jadi tidak butuh izin administrator.
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=spotify-rust-{#Versi}-windows-x64-setup
SetupIconFile=assets\icons\windows.ico
UninstallDisplayIcon={app}\icon.ico
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Files]
Source: "target\release\spotify-rust.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\icons\windows.ico"; DestDir: "{app}"; DestName: "icon.ico"; Flags: ignoreversion

[Tasks]
Name: desktop; Description: "Buat pintasan di desktop"

[Icons]
Name: "{autoprograms}\Spotify Rust"; Filename: "{app}\spotify-rust.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Spotify Rust"; Filename: "{app}\spotify-rust.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktop

[Run]
Filename: "{app}\spotify-rust.exe"; Description: "Buka Spotify Rust"; Flags: nowait postinstall skipifsilent
; Pembaruan dari dalam aplikasi memakai /buka=1; lihat src/update.rs.
Filename: "{app}\spotify-rust.exe"; Flags: nowait; Check: BukaLagi

[Code]
function BukaLagi: Boolean;
begin
  Result := ExpandConstant('{param:buka|0}') = '1';
end;
