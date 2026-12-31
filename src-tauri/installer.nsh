; Windows keeps old icons for shortcuts and the taskbar until something tells it to look again.
!macro NSIS_HOOK_POSTINSTALL
  ; SHCNE_ASSOCCHANGED
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
