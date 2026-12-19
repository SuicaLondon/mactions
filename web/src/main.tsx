import './styles/index.css';

import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import App from './app/components/App';
import { startAppSession } from './app/session/start-app-session';
import { createQueryClient } from './shared/api/query-client';

const client = createQueryClient();
await startAppSession();
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
