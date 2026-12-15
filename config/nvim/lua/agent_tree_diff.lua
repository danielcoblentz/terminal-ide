-- Diff view for agent-tree: one read-only buffer showing the whole file the way `git diff` does,
-- added lines in green and deleted lines in red. Ctrl+d switches to the plain file and back.
local M = {}

local GIT_TIMEOUT_MS = 10000
local WHOLE_FILE_CONTEXT = '-U100000'
local TOGGLE_KEY = '<C-d>'
local highlight_namespace = vim.api.nvim_create_namespace('agent_tree_diff')

local function report(message)
  vim.notify('[agent-tree-diff] ' .. message, vim.log.levels.ERROR)
end

local function nearest_existing_directory(path)
  local directory = vim.fs.dirname(path)
  while vim.fn.isdirectory(directory) == 0 do
    directory = vim.fs.dirname(directory)
  end
  return directory
end

-- git.exe for Windows checkouts: Linux git on /mnt/c is slow and reports line-ending changes
local function run_git(directory, arguments)
  local drive, rest = directory:match('^/mnt/(%a)(.*)$')
  local command = { 'git', '-C', directory }
  if drive then
    command = { 'git.exe', '-C', drive:upper() .. ':' .. (rest == '' and '/' or rest) }
  end
  local ok, result = pcall(function()
    return vim.system(vim.list_extend(command, arguments), { text = true }):wait(GIT_TIMEOUT_MS)
  end)
  if not ok then
    return { code = -1, stdout = '', stderr = tostring(result) }
  end
  return result
end

local function read_diff(path, base)
  local directory = nearest_existing_directory(path)
  local relative_path = path:sub(#directory + 2)
  local is_tracked = run_git(directory, { 'ls-files', '--error-unmatch', '--', relative_path }).code == 0
  local is_new_file = not is_tracked and vim.uv.fs_stat(path) ~= nil
  local arguments = { 'diff', '--no-color', WHOLE_FILE_CONTEXT }
  if is_new_file then
    vim.list_extend(arguments, { '--no-index', '--', '/dev/null', relative_path })
  else
    vim.list_extend(arguments, { base or 'HEAD', '--', relative_path })
  end
  local result = run_git(directory, arguments)
  -- --no-index exits 1 when the files differ
  if result.code ~= 0 and not (is_new_file and result.code == 1) then
    return nil, 'git diff failed for ' .. path .. ': ' .. (result.stderr or '')
  end
  return (result.stdout or ''):gsub('\r', '')
end

-- drops git's header, keeping the lines after the first @@ (binary files have none, so keep all)
local function diff_body(diff)
  local lines = vim.split(diff, '\n', { trimempty = true })
  for index, text in ipairs(lines) do
    if text:sub(1, 2) == '@@' then
      return vim.list_slice(lines, index + 1)
    end
  end
  return lines
end

local function diff_buffer(name)
  local existing = vim.fn.bufnr('^' .. vim.fn.fnameescape(name) .. '$')
  if existing ~= -1 then
    return existing
  end
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_name(buffer, name)
  vim.bo[buffer].bufhidden = 'wipe'
  return buffer
end

-- the file line shown at `diff_line`: deleted lines are not in the file, so they are not counted
local function file_line_at(lines, diff_line)
  local file_line = 0
  for index = 1, diff_line do
    if lines[index]:sub(1, 1) ~= '-' then
      file_line = file_line + 1
    end
  end
  return math.max(file_line, 1)
end

local function show_plain_file(path, lines, base)
  if not vim.uv.fs_stat(path) then
    return report('the file was deleted, there is nothing to show: ' .. path)
  end
  local file_line = file_line_at(lines, vim.api.nvim_win_get_cursor(0)[1])
  vim.cmd.edit(vim.fn.fnameescape(path))
  local file_buffer = vim.api.nvim_get_current_buf()
  pcall(vim.api.nvim_win_set_cursor, 0, { file_line, 0 })
  vim.keymap.set('n', TOGGLE_KEY, function()
    vim.keymap.del('n', TOGGLE_KEY, { buffer = file_buffer })
    M.open(path, nil, base)
  end, { buffer = file_buffer, desc = 'Back to the agent-tree diff' })
end

--- Shows the git diff of `path` in the current window: against `base` (such as 'HEAD~1', for a
--- checked-out commit) when given, else against HEAD.
function M.open(path, _, base)
  local diff, failure = read_diff(path, base)
  if not diff then
    return report(failure)
  end
  local lines = diff_body(diff)
  if #lines == 0 then
    lines = { 'no changes in ' .. path }
  end
  vim.api.nvim_set_hl(0, 'AgentTreeAdded', { fg = '#b7f0b1', bg = '#1f4a2c' })
  vim.api.nvim_set_hl(0, 'AgentTreeRemoved', { fg = '#ffb3c0', bg = '#5a2030' })

  local buffer = diff_buffer('agent-diff://' .. path)
  vim.bo[buffer].modifiable = true
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
  vim.bo[buffer].modifiable = false
  vim.api.nvim_buf_clear_namespace(buffer, highlight_namespace, 0, -1)
  local first_change
  for index, text in ipairs(lines) do
    local group = ({ ['+'] = 'AgentTreeAdded', ['-'] = 'AgentTreeRemoved' })[text:sub(1, 1)]
    if group then
      first_change = first_change or index
      vim.api.nvim_buf_set_extmark(buffer, highlight_namespace, index - 1, 0, {
        end_col = #text,
        hl_group = group,
        line_hl_group = group,
        priority = 200,
      })
    end
  end
  vim.keymap.set('n', TOGGLE_KEY, function()
    show_plain_file(path, lines, base)
  end, { buffer = buffer, desc = 'Show the file without the diff' })
  -- Esc saves everywhere else, which fails on this unsavable buffer
  vim.keymap.set('n', '<Esc>', '<Nop>', { buffer = buffer })
  vim.api.nvim_set_current_buf(buffer)
  vim.api.nvim_win_set_cursor(0, { first_change or 1, 0 })
  vim.cmd('normal! zz')
end

return M
