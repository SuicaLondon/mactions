import './styles/index.css';

import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import App from './app/components/App';
import { startAppSession } from './app/session/start-app-session';
import { startStorageAccess } from './features/storage/models/access';
import { createQueryClient } from './shared/api/query-client';

const client = createQueryClient();
startStorageAccess();
startAppSession();
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>
  </StrictMode>,
);
