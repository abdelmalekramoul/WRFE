WRFE (Windows Rusty File Explorer) 1.0.0
========================================

Read this before you install. WRFE has not been tried on a real Windows PC yet: you are the first. It was built and tried only in a
program that imitates Windows, and that cannot test the part that replaces the file window.


INSTALL
1. Double-click WRFE-Install-1.0.0.exe.
2. Windows may say "Windows protected your PC". That is because the file is not signed. Click "More info", then "Run anyway".
3. At the end, leave "Open the setup and test window" ticked.

No administrator password is needed. It is installed for your user only.


TEST
1. In the setup and test window, press "Check now" (page Start).
2. Open the page Test and try each button. WRFE's own file window should open.
3. Then try other programs: Notepad (Open, Save as), Paint, your web browser (upload a file, save a picture).
   Close a program and open it again if it was already running during the installation.
4. To report what happened, use "Copy the results" and paste them into the chat.


IF SOMETHING GOES WRONG (no file window, a program closes by itself, anything strange)
Do the first of these that works:
1. In "WRFE Setup and test" (Start menu), page Help: "Stop WRFE everywhere now". Every program uses Windows' own window again.
2. Page Start: "Put Windows back as it was".
3. If WRFE does not start at all: open the folder
       %LOCALAPPDATA%\WRFE Backup
   double-click "Put Windows back (double-click).reg" and answer Yes.
   (Copy the line above into the address bar of File Explorer.)


REMOVE
Windows Settings > Apps > Installed apps > WRFE > Uninstall.
It puts Windows back first and checks that. If it cannot, it deletes nothing and tells you.


WHAT WRFE CANNOT DO
- Programs that run "as administrator" keep Windows' window.
- Some programs may keep Windows' window: very old programs with their own window, apps from the Microsoft Store, and a short list of
  programs that WRFE leaves alone on purpose.
- On a PC with "Smart App Control" switched on, Windows will probably block WRFE completely, because it is not signed.
- ARM PCs cannot use the replacement.
- It needs 64-bit Windows 10 or 11. It serves both 64-bit and 32-bit programs.
- The words added for WRFE are in English and Arabic only.


ABOUT
WRFE is based on the file explorer of rustyfiles by Ozer Guzel (gelenmedya), MIT licence:
https://github.com/gelenmedya/rustyfiles
The licence texts are installed next to WRFE.
 
