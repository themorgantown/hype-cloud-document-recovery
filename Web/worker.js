'use strict';

const CHUNK = 256 * 1024;

async function recover({ module, jobs }) {
  const reader = new FileReaderSync();
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const blobs = new Map(jobs.map(({ file }, index) => [index + 1, { file }]));
  let nextId = jobs.length + 1;
  let memory;
  let started = 0;
  let recovered = 0;
  let lastUpdate = -Infinity;
  let name;
  let fatal;
  const errors = [];

  const bytes = (pointer, length) => new Uint8Array(memory.buffer, pointer, length);

  function progress() {
    const now = performance.now();
    if (now - lastUpdate < 400) return;
    lastUpdate = now;
    self.postMessage({ progress: true, started, recovered, failed: errors.length });
  }

  function flush(blob) {
    if (blob.used) {
      blob.parts.push(new Blob([blob.buffer.subarray(0, blob.used)]));
      blob.used = 0;
    }
  }

  const browser = {
    input_name(index, pointer, length) {
      const encoded = encoder.encode(jobs[index].path);
      if (length) bytes(pointer, length).set(encoded);
      return encoded.length;
    },
    input_size: index => BigInt(jobs[index].file.size),
    start_input(index) {
      started = index + 1;
      progress();
    },
    blob_read(id, offset, pointer, length) {
      try {
        const blob = blobs.get(id);
        const start = Number(offset);
        const cacheStart = Math.floor(start / CHUNK) * CHUNK;
        if (blob.cacheStart !== cacheStart) {
          blob.cache = new Uint8Array(reader.readAsArrayBuffer(blob.file.slice(cacheStart, cacheStart + CHUNK)));
          blob.cacheStart = cacheStart;
        }
        const view = blob.cache.subarray(start - cacheStart, start - cacheStart + length);
        bytes(pointer, view.length).set(view);
        return view.length;
      } catch {
        return -1;
      }
    },
    blob_create() {
      try {
        const id = nextId++;
        blobs.set(id, { parts: [], buffer: new Uint8Array(CHUNK), used: 0 });
        return id;
      } catch {
        return 0;
      }
    },
    blob_write(id, pointer, length) {
      try {
        const blob = blobs.get(id);
        const data = bytes(pointer, length);
        let offset = 0;
        while (offset < data.length) {
          const next = Math.min(offset + CHUNK - blob.used, data.length);
          blob.buffer.set(data.subarray(offset, next), blob.used);
          blob.used += next - offset;
          offset = next;
          if (blob.used === CHUNK) flush(blob);
        }
        return length;
      } catch {
        return -1;
      }
    },
    blob_seal(id) {
      try {
        const blob = blobs.get(id);
        flush(blob);
        const file = new Blob(blob.parts);
        blobs.set(id, { file });
        return BigInt(file.size);
      } catch {
        return -1n;
      }
    },
    blob_drop: id => blobs.delete(id),
    report(kind, path, pathLength, reason, reasonLength) {
      if (kind === 0) recovered++;
      if (kind === 1) errors.push([decoder.decode(bytes(path, pathLength)), decoder.decode(bytes(reason, reasonLength))]);
      if (kind === 2) name = decoder.decode(bytes(path, pathLength));
      if (kind === 3) fatal = decoder.decode(bytes(reason, reasonLength));
      progress();
    }
  };

  const instance = await WebAssembly.instantiate(module, { browser });
  memory = instance.exports.memory;
  const date = new Date();
  const stamp = ((date.getFullYear() - 1980) << 25 | (date.getMonth() + 1) << 21 | date.getDate() << 16 |
    date.getHours() << 11 | date.getMinutes() << 5 | date.getSeconds() >> 1) >>> 0;
  const id = instance.exports.hfr_run(jobs.length, stamp);
  const output = blobs.get(id)?.file;
  self.postMessage({ name, recovered, errors, fatal, zip: output?.slice(0, output.size, 'application/zip') });
}

self.onmessage = ({ data }) => {
  recover(data).catch(() => self.postMessage({ fatal: 'The browser could not finish this batch. Try a smaller selection.' }));
};
