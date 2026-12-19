-- only code that gets compiled, markdown, and start scripts; never build output
local source_extensions = { 'rs', 'kt', 'kts', 'java', 'cs', 'xaml', 'sql', 'toml', 'md', 'ps1', 'sh', 'bat', 'cmd', 'ts', 'tsx', 'js', 'jsx', 'json', 'css', 'html', 'py', 'c', 'cc', 'cpp', 'h', 'hpp' }
local source_globs = {}
for _, extension in ipairs(source_extensions) do
  table.insert(source_globs, '*.' .. extension)
end
local build_output_folders = {
  'target', 'build', '.gradle', 'node_modules', 'generated', 'dist', 'out', '.idea', '.git',
}
-- search nvim's current folder; `o <path>` in the pane beside nvim moves it to that project
local function project_root() return vim.fn.getcwd() end
local function source_only() return { cwd = project_root(), ft = source_extensions, exclude = build_output_folders } end
local function source_only_grep() return { cwd = project_root(), glob = source_globs, exclude = build_output_folders } end
-- every file under nvim's folder, hidden and gitignored ones too; only .git and build output are skipped
local function everything() return { cwd = project_root(), hidden = true, ignored = true, exclude = build_output_folders } end

return {
  {
    'stevearc/oil.nvim',
    opts = { view_options = { show_hidden = true } },
    cmd = 'Oil',
    keys = { { '<leader>e', '<cmd>Oil<cr>', desc = 'File Browser' } },
  },
  {
    'folke/snacks.nvim',
    priority = 1000,
    lazy = false,
    opts = {
      picker = {
        enabled = true,
        -- follow symlinks
        sources = {
          files = { follow = true },
          grep = { follow = true },
        },
      },
      notifier = { enabled = true },
      input = { enabled = true },
    },
    keys = {
      { '<leader>f', function() Snacks.picker.files(everything()) end, desc = 'Find All Files' },
      { '<leader>F', function() Snacks.picker.files(source_only()) end, desc = 'Find Code Files' },
      { '<leader>s', function() Snacks.picker.grep(everything()) end,  desc = 'Search All Text' },
      { '<leader>S', function() Snacks.picker.grep(source_only_grep()) end,  desc = 'Search Code Text' },
      { '<leader>b', function() Snacks.picker.buffers() end, desc = 'Buffers' },
      { 'gd', function() Snacks.picker.lsp_definitions() end, desc = 'Goto Definition' },
    },
  },
}
