;;; mote-mode.el --- Mote (written by `mote editor emacs`)  -*- lexical-binding: t; -*-
(define-derived-mode mote-mode prog-mode "Mote"
  "Major mode for Mote programs."
  (setq-local comment-start "// " comment-end "" indent-tabs-mode nil tab-width 2)
  (modify-syntax-entry ?/ ". 12" mote-mode-syntax-table)
  (modify-syntax-entry ?\n ">" mote-mode-syntax-table)
  (modify-syntax-entry ?` "\"" mote-mode-syntax-table)
  (setq-local font-lock-defaults
              '((("\\_<\\(state\\|derive\\|resource\\|live\\|let\\|fn\\|action\\|rule\\|component\\|shape\\|model\\|task\\)\\_>[ \t]+\\([A-Za-z_][A-Za-z0-9_]*\\)"
                  (1 font-lock-keyword-face) (2 font-lock-function-name-face))
                 ("\\_<\\(server\\|off\\|main\\|extern\\|local\\|job\\|if\\|else\\|for\\|in\\|while\\|return\\|break\\|continue\\|use\\|app\\|route\\|watch\\|every\\|after\\|atomic\\|test\\|expect\\|try\\|persist\\|requires\\|newest\\)\\_>" . font-lock-keyword-face)
                 ("\\_<\\(true\\|false\\|none\\)\\_>" . font-lock-constant-face)
                 ("\\_<[A-Z][A-Za-z0-9_]*\\_>" . font-lock-type-face)
                 ("\\_<\\([a-z][A-Za-z0-9-]*\\)=" 1 font-lock-variable-name-face)))))
(add-to-list 'auto-mode-alist '("\\.mote\\'" . mote-mode))
(with-eval-after-load 'eglot
  (add-to-list 'eglot-server-programs '(mote-mode . ("MOTE_BIN" "lsp"))))
(add-hook 'mote-mode-hook (lambda () (when (fboundp 'eglot-ensure) (eglot-ensure))))
(provide 'mote-mode)
;;; mote-mode.el ends here
