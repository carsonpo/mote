-- Mote for Neovim (written by `mote editor neovim`): the file type, and the language server.
vim.filetype.add({ extension = { mote = "mote" } })
vim.api.nvim_create_autocmd("FileType", {
  pattern = "mote",
  callback = function(args)
    vim.bo[args.buf].expandtab = true
    vim.bo[args.buf].shiftwidth = 2
    vim.bo[args.buf].softtabstop = 2
    vim.bo[args.buf].commentstring = "// %s"
    local dir = vim.fs.dirname(vim.api.nvim_buf_get_name(args.buf))
    local found = vim.fs.find({ "mote.toml", "app.mote", ".git" }, { upward = true, path = dir })[1]
    local id = vim.lsp.start({ name = "mote", cmd = { "MOTE_BIN", "lsp" }, root_dir = found and vim.fs.dirname(found) or dir })
    if id and vim.lsp.inlay_hint then pcall(vim.lsp.inlay_hint.enable, true, { bufnr = args.buf }) end
  end,
})
