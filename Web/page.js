'use strict';

const drop = document.getElementById('drop');
const fileInput = document.getElementById('file-input');
const folderInput = document.getElementById('folder-input');
const results = document.getElementById('results');
const selectionNotice = document.getElementById('selection-notice');
const workerSource = new Blob([document.getElementById('recovery-worker').textContent], { type: 'text/javascript' });
const MAX_INPUTS = 10_000;
const ARCHIVE_NAME = /\.(hype|pkgf|zip|tar|tgz|tar\.gz)[ ()\d]*$/i;
let wasm;
let queue = Promise.resolve();

function add(parent, tag, text) {
  const element = document.createElement(tag);
  element.textContent = text;
  parent.append(element);
  return element;
}

function isPackageFolder(name) {
  return /\.hype$/i.test(name) || name === '__MACOSX';
}

function isFolderDownload(path) {
  const parts = path.split('/');
  const name = parts.pop();
  return !parts.some(isPackageFolder) && !name.startsWith('._') && ARCHIVE_NAME.test(name);
}

async function recover(jobs, signal, progress) {
  const module = await (wasm ??= WebAssembly.compile(Uint8Array.from(
    atob(document.getElementById('wasm').textContent), char => char.charCodeAt(0))));
  if (signal.aborted) return null;
  const workerUrl = URL.createObjectURL(workerSource);
  let worker;
  try {
    worker = new Worker(workerUrl);
    return await new Promise((resolve, reject) => {
      signal.addEventListener('abort', () => resolve(null), { once: true });
      worker.onmessage = ({ data }) => {
        if (data.progress) progress(data);
        else resolve(data);
      };
      worker.onerror = reject;
      worker.onmessageerror = reject;
      worker.postMessage({ jobs, module });
    });
  } finally {
    worker?.terminate();
    URL.revokeObjectURL(workerUrl);
  }
}

function download(parent, name, blob, label, urls) {
  const link = add(parent, 'a', label);
  link.download = name;
  link.href = URL.createObjectURL(blob);
  urls.push(link.href);
}

async function handle(row, jobs, status, cancel, controller) {
  const urls = [];
  try {
    if (controller.signal.aborted) {
      status.textContent = 'Recovery cancelled.';
      return;
    }
    status.textContent = 'Preparing recovery…';
    const result = await recover(jobs, controller.signal, ({ started, recovered, failed }) => {
      status.textContent = `Reading input ${started} of ${jobs.length} · ${recovered} recovered · ${failed} reported`;
    });
    if (!result) {
      status.textContent = 'Recovery cancelled.';
      return;
    }
    if (result.fatal) throw new Error(result.fatal);
    const { zip, name, recovered, errors } = result;
    row.dataset.state = zip ? 'ok' : 'error';
    status.textContent = `${recovered} ${recovered === 1 ? 'document' : 'documents'} recovered${errors.length ? ` · ${errors.length} could not be recovered` : ''}`;
    if (zip) {
      download(add(row, 'p', ''), name, zip, 'Download recovery ZIP', urls);
      add(row, 'p', 'Unzip the download on your Mac and open the recovered documents in Hype.');
    }
    if (errors.length) {
      const detail = add(row, 'details', '');
      add(detail, 'summary', 'Files that could not be recovered');
      const list = add(detail, 'ul', '');
      for (const [path, reason] of errors.slice(0, 25)) add(list, 'li', `${path} — ${reason}`);
      if (errors.length > 25) {
        const report = new Blob(errors.map(([path, reason]) => `${path}\t${reason}\n`), { type: 'text/plain;charset=utf-8' });
        download(add(detail, 'p', ''), 'Hype Recovery Report.txt', report, 'Download the full report', urls);
      }
      if (!zip) detail.open = true;
    }
  } catch (err) {
    row.dataset.state = 'error';
    status.textContent = err.message || 'The browser could not finish this batch. Try a smaller selection.';
  } finally {
    cancel.remove();
    const remove = add(row, 'button', 'Remove result');
    remove.type = 'button';
    remove.addEventListener('click', () => {
      for (const url of urls) URL.revokeObjectURL(url);
      row.remove();
    });
  }
}

function enqueue(jobs, truncated = false) {
  selectionNotice.textContent = '';
  if (!jobs.length) {
    selectionNotice.textContent = 'No Hype archives found in the selection. Choose downloaded Hype files, a folder of downloads, or a ZIP.';
    return;
  }
  const row = add(results, 'li', '');
  add(row, 'strong', jobs.length === 1 ? jobs[0].path : `${jobs.length} selected files`);
  const status = add(row, 'p', 'Waiting to recover…');
  status.setAttribute('role', 'status');
  if (truncated) add(row, 'p', 'Only the first 10,000 archives were selected. Recover the rest in another batch.');
  const controller = new AbortController();
  const cancel = add(row, 'button', 'Cancel recovery');
  cancel.type = 'button';
  cancel.addEventListener('click', () => {
    controller.abort();
    status.textContent = 'Recovery cancelled.';
  }, { once: true });
  queue = queue.then(() => handle(row, jobs, status, cancel, controller));
}

fileInput.addEventListener('change', () => {
  const files = [...fileInput.files];
  fileInput.value = '';
  enqueue(files.slice(0, MAX_INPUTS).map(file => ({ file, path: file.name })), files.length > MAX_INPUTS);
});

folderInput.addEventListener('change', () => {
  const jobs = [];
  for (const file of folderInput.files) {
    const path = file.webkitRelativePath || file.name;
    if (!isFolderDownload(path)) continue;
    jobs.push({ file, path });
    if (jobs.length > MAX_INPUTS) break;
  }
  folderInput.value = '';
  enqueue(jobs.slice(0, MAX_INPUTS), jobs.length > MAX_INPUTS);
});

async function addDroppedEntry(entry, path, jobs, inaccessible) {
  if (entry.isFile) {
    if (path && !isFolderDownload(path)) return;
    const file = await new Promise((resolve, reject) => entry.file(resolve, reject));
    jobs.push({ file, path: path || file.name });
    return;
  }
  if (!entry.isDirectory || isPackageFolder(entry.name)) return;
  const reader = entry.createReader();
  while (jobs.length <= MAX_INPUTS) {
    const children = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
    if (!children.length) return;
    for (const child of children) {
      const childPath = `${path || entry.name}/${child.name}`;
      try {
        await addDroppedEntry(child, childPath, jobs, inaccessible);
      } catch {
        inaccessible.push(childPath);
      }
      if (jobs.length > MAX_INPUTS) return;
    }
  }
}

addEventListener('dragover', event => { event.preventDefault(); drop.classList.add('over'); });
addEventListener('dragleave', () => drop.classList.remove('over'));
addEventListener('drop', async event => {
  event.preventDefault();
  drop.classList.remove('over');
  const items = [...(event.dataTransfer.items ?? [])]
    .filter(item => item.kind === 'file')
    .map(item => ({ entry: item.webkitGetAsEntry?.(), file: item.getAsFile() }));
  const files = [...event.dataTransfer.files];
  const jobs = [];
  selectionNotice.textContent = 'Reading selection…';
  const inaccessible = [];
  for (const { entry, file } of items) {
    try {
      if (entry) await addDroppedEntry(entry, '', jobs, inaccessible);
      else if (file) jobs.push({ file, path: file.name });
    } catch {
      inaccessible.push(entry?.name || file?.name || 'Dropped folder');
    }
    if (jobs.length > MAX_INPUTS) break;
  }
  if (!items.length) jobs.push(...files.slice(0, MAX_INPUTS + 1).map(file => ({ file, path: file.name })));
  enqueue(jobs.slice(0, MAX_INPUTS), jobs.length > MAX_INPUTS);
  if (inaccessible.length) {
    selectionNotice.textContent = `Could not read ${inaccessible.length} dropped items. Try choosing them with the file or folder picker.`;
  }
});
