//! Exclusive advisory file locks. Dropping the guard unlocks the file.
use fs2::FileExt;
use std::{fs::File, io};

/// Holds an exclusive lock on a file until dropped.
pub struct FileLock(File);

impl FileLock {
    /// Fails at once while another open of the file holds the lock.
    pub(crate) fn try_exclusive(file: File) -> io::Result<Self> {
        file.try_lock_exclusive()?;
        Ok(Self(file))
    }

    /// Waits until the current holder releases the lock.
    pub(crate) fn exclusive(file: File) -> io::Result<Self> {
        file.lock_exclusive()?;
        Ok(Self(file))
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Closing the descriptor releases the lock only once every copy of it is closed. A
        // child process being started on another thread holds a copy until it executes its
        // program, so without this the next attempt can find a lock that nobody holds.
        let _ = FileExt::unlock(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::FileLock;
    use std::fs::File;

    #[test]
    fn dropping_the_guard_frees_the_lock_while_a_copy_of_its_descriptor_is_open() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("operation.lock");
        let guard = FileLock::try_exclusive(File::create(&path).unwrap()).unwrap();
        // The copy a child process holds between its creation and the start of its program.
        let inherited = guard.0.try_clone().unwrap();
        assert!(FileLock::try_exclusive(File::open(&path).unwrap()).is_err());
        drop(guard);
        assert!(FileLock::try_exclusive(File::open(&path).unwrap()).is_ok());
        drop(inherited);
    }
}
