import { io } from 'socket.io-client';

const url = process.env.NAS_LISTENER_URL ?? 'http://127.0.0.1:6621';
const event = process.env.NAS_LISTENER_EVENT ?? 'script_iframe_updated';

const socket = io(url, { transports: ['websocket'] });

socket.on('connect', () => {
  // eslint-disable-next-line no-console
  console.log(`[emit] connected (${socket.id}), triggering: ${event}`);
  socket.emit('trigger', { event });
  socket.close();
});

socket.on('connect_error', err => {
  // eslint-disable-next-line no-console
  console.error(`[emit] connect_error: ${err?.message ?? String(err)}`);
  process.exitCode = 1;
});

