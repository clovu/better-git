use std::sync::{Arc, LockResult, Mutex, MutexGuard};

pub struct Shared<T>(Arc<Mutex<T>>);

impl<T> Shared<T> {
    pub fn new(val: T) -> Self {
        Self(Arc::new(Mutex::new(val)))
    }

    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        self.0.lock()
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(T::default())))
    }
}

impl<T> From<&Shared<T>> for Arc<Mutex<T>> {
    fn from(value: &Shared<T>) -> Self {
        Arc::clone(&value.0)
    }
}

impl<T> AsRef<Arc<Mutex<T>>> for Shared<T> {
    fn as_ref(&self) -> &Arc<Mutex<T>> {
        &self.0
    }
}

impl<T> From<Arc<Mutex<T>>> for Shared<T> {
    fn from(value: Arc<Mutex<T>>) -> Self {
        Shared(value)
    }
}