use std::{
    cell::UnsafeCell,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicBool, Ordering},
};

pub struct SpinLock {
    locked: AtomicBool,
}

impl SpinLock {
    pub const fn new() -> Self {
        Self {
            locked: AtomicBool::new(false),
        }
    }

    /// Acquire/Release ordering is used to ensure that whatever data was modified before the release happens-before the data is read when acquiring the lock
    pub fn lock(&self) {
        while self.locked.swap(true, Ordering::Acquire) {
            std::hint::spin_loop();
        }
    }

    /// This may result in different instructions than the lock method
    pub fn _lock(&self) {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            std::hint::spin_loop();
        }
    }

    pub fn unlock(&self) {
        self.locked.store(false, Ordering::Release);
    }
}

pub struct USpinLock<T> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// By default, UnsafeCell<T> does not implement Sync, which means this cannot be shared between threads... We must impl Sync for our SpinLock
// Since the lock can be used to send values of type T from one thread to another, we must limit this promise to types
// that are safe to send between threads (Send).
// Note: we don't require that T is Sync, because our USpinLock<T> will only allow one thread at a time to access the T it protects.
// Conversely, a RwLock would require T to be Sync.
unsafe impl<T> Sync for USpinLock<T> where T: Send {}

impl<T> USpinLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    // Our lock method must return a &mut T
    // If we pretend that unlock() doesn't exist, this would be perfectly safe.  However the lifetime of &mut T was elided to that of the struct,
    // and therefore, it the lifetime of the returned reference needs to be limited until the next call to unlock().
    pub fn _lock(&self) -> &mut T {
        while self.locked.swap(true, Ordering::Acquire) {
            std::hint::spin_loop();
        }
        unsafe { &mut *self.value.get() }
    }

    pub fn lock(&self) -> Guard<'_, T> {
        while self.locked.swap(true, Ordering::Acquire) {
            std::hint::spin_loop();
        }
        Guard { lock: self }
    }

    // Safety: The &mut T from lock() must be gone!
    // (And no cheating by keeping reference to fields of that T around!)
    // pub unsafe fn unlock(&self) {
    //     self.locked.store(false, Ordering::Release);
    // }
}

// To be able to provide a fully safe interface, we need to tie the unlocking operation to the end of the &mut T.
// We can do that by wrapping this reference in our own type that behaves like a reference, but also implements the Drop
// trait to do something when it is dropped.

pub struct Guard<'a, T> {
    lock: &'a USpinLock<T>,
}

impl<T> Deref for Guard<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        // Safe: The very existence of this Guard
        // guarantees we've exclusively locked the lock.
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> DerefMut for Guard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        // Safe: The very existence of this Guard
        // guarantees we've exclusively locked the lock.
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for Guard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}
