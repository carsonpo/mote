" Mote: colours for Vim and Neovim (written by `mote editor vim`).
if exists("b:current_syntax") | finish | endif
syn case match
syn match   moteComment  "//.*$" contains=@Spell
syn region  moteString   start=+"+ skip=+\\.+ end=+"+ oneline
syn region  moteString   start=+'+ skip=+\\.+ end=+'+ oneline
syn region  moteString   start=+r"+ end=+"+ oneline
syn region  moteTemplate start=+`+ skip=+\\.+ end=+`+ contains=moteHole
syn region  moteHole     matchgroup=moteHoleEnds start=+\${+ end=+}+ contained contains=TOP
syn match   moteNumber   "\<\d\+\(\.\d\+\)\=\(px\|rem\|em\|vh\|vw\|ms\|s\|%\)\=\>"
syn match   moteNumber   "\<0x\x\+\>"
syn match   moteColor    "#\x\{3,8}\>"
syn keyword moteDeclare  state derive resource live let fn action rule component shape model task part nextgroup=moteName skipwhite
syn keyword moteWhere    server off main extern local job wasm rust wants
syn keyword moteKeyword  if else for in while return break continue match use app route watch every after atomic test expect given migrate try shortcut fill slot wait new
syn keyword moteWord     persist requires limit newest confirmed readonly dropped index unique check key hidden private was anyone fail
syn keyword moteConstant true false none me now
syn keyword moteType     string number bool json bytes id time int file picked
syn match   moteName     "\<\h\w*" contained
syn match   moteComponent "\<\u\w*\>"
syn match   moteAttr     "\<[a-z][a-zA-Z0-9-]*\ze=[^=>]"
syn match   moteTag      "^\s*\zs[a-z][a-z0-9]*\ze\(\s\+[a-z-]\+=\|\s\+[\"`(]\|\s*$\)"
syn match   moteCall     "\<\h\w*\ze("
hi def link moteComment Comment
hi def link moteString String
hi def link moteTemplate String
hi def link moteHoleEnds Special
hi def link moteNumber Number
hi def link moteColor Constant
hi def link moteDeclare Keyword
hi def link moteWhere StorageClass
hi def link moteKeyword Statement
hi def link moteWord Keyword
hi def link moteConstant Boolean
hi def link moteType Type
hi def link moteName Identifier
hi def link moteComponent Type
hi def link moteAttr Identifier
hi def link moteTag Tag
hi def link moteCall Function
let b:current_syntax = "mote"
