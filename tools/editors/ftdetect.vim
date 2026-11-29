" Mote (written by `mote editor vim`).
autocmd BufRead,BufNewFile *.mote setfiletype mote
autocmd FileType mote setlocal expandtab shiftwidth=2 softtabstop=2 commentstring=//\ %s autoindent
