import { storeToRefs } from 'pinia';
import { useAuthStore } from '@/features/auth';

/** Ergonomic reactive facade over the Pinia auth store. */
export function useAuth() {
  const store = useAuthStore();
  const {
    authConfig,
    user,
    settings,
    toggles,
    apiKeys,
    accessToken,
    initialized,
    loading,
    error,
    isAuthenticated,
    devLoginAvailable,
    firebaseAuthAvailable,
  } = storeToRefs(store);

  return {
    authConfig,
    user,
    settings,
    toggles,
    apiKeys,
    accessToken,
    initialized,
    loading,
    error,
    isAuthenticated,
    devLoginAvailable,
    firebaseAuthAvailable,
    bootstrap: store.bootstrap,
    signInWithGoogle: store.signInWithGoogle,
    signInDev: store.signInDev,
    signOut: store.signOut,
    refreshMe: store.refreshMe,
    getAccessToken: () => store.accessToken,
  };
}
