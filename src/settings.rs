use core::sync::atomic::{AtomicU16, Ordering};

use defmt::Debug2Format;
use ekv::{
    Database, config,
    flash::{self, PageID},
};
use embassy_rp::{
    flash::{Blocking, Flash},
    peripherals::FLASH,
};
use embassy_sync::{
    blocking_mutex::raw::{CriticalSectionRawMutex, NoopRawMutex},
    signal::Signal,
};
use embedded_storage::nor_flash::{NorFlash, ReadNorFlash};

pub static SAVE_SETTINGS_CHANNEL: Signal<CriticalSectionRawMutex, ()> = Signal::new();

pub static MAX_CURRENT_UA: AtomicU16 = AtomicU16::new(800);
pub static TARGET_LYE_LU: AtomicU16 = AtomicU16::new(50);
pub static RAMP_TIME_MS: AtomicU16 = AtomicU16::new(1000);

const FLASH_SIZE: usize = 8 * 1024 * 1024;
const FLASH_START: usize = 6144 * 1024;

// Workaround for alignment requirements.
#[repr(C, align(4))]
struct AlignedBuf<const N: usize>([u8; N]);

struct DbFlash<T: NorFlash + ReadNorFlash> {
    start: usize,
    flash: T,
}

impl<T: NorFlash + ReadNorFlash> flash::Flash for DbFlash<T> {
    type Error = T::Error;

    fn page_count(&self) -> usize {
        config::MAX_PAGE_COUNT
    }

    async fn erase(&mut self, page_id: PageID) -> Result<(), <DbFlash<T> as flash::Flash>::Error> {
        self.flash.erase(
            (self.start + page_id.index() * config::PAGE_SIZE) as u32,
            (self.start + page_id.index() * config::PAGE_SIZE + config::PAGE_SIZE) as u32,
        )
    }

    async fn read(
        &mut self,
        page_id: PageID,
        offset: usize,
        data: &mut [u8],
    ) -> Result<(), <DbFlash<T> as flash::Flash>::Error> {
        let address = self.start + page_id.index() * config::PAGE_SIZE + offset;
        let mut buf = AlignedBuf([0; config::PAGE_SIZE]);
        self.flash.read(address as u32, &mut buf.0[..data.len()])?;
        data.copy_from_slice(&buf.0[..data.len()]);
        Ok(())
    }

    async fn write(
        &mut self,
        page_id: PageID,
        offset: usize,
        data: &[u8],
    ) -> Result<(), <DbFlash<T> as flash::Flash>::Error> {
        let address = self.start + page_id.index() * config::PAGE_SIZE + offset;
        let mut buf = AlignedBuf([0; config::PAGE_SIZE]);
        buf.0[..data.len()].copy_from_slice(data);
        self.flash.write(address as u32, &buf.0[..data.len()])
    }
}

pub struct SettingsStore<'a> {
    db: Database<DbFlash<Flash<'a, FLASH, Blocking, FLASH_SIZE>>, NoopRawMutex>,
}

impl<'a> SettingsStore<'a> {
    pub async fn new(flash: Flash<'a, FLASH, Blocking, FLASH_SIZE>) -> Self {
        let flash: DbFlash<Flash<_, _, FLASH_SIZE>> = DbFlash {
            flash,
            start: FLASH_START,
        };
        let db = Database::<_, NoopRawMutex>::new(flash, ekv::Config::default());

        if db.mount().await.is_err() {
            db.format().await.unwrap();
        }

        let mut buf = [0; 2];

        {
            let tx = db.read_transaction().await;
            if tx.read(b"MAX_CURRENT_UA", &mut buf).await.is_ok() {
                let val = u16::from_le_bytes(buf);
                if val <= 2300 {
                    MAX_CURRENT_UA.store(val, Ordering::Relaxed);
                }
            }

            if tx.read(b"TARGET_LYE_LU", &mut buf).await.is_ok() {
                let val = u16::from_le_bytes(buf);
                if val <= 80 {
                    TARGET_LYE_LU.store(val, Ordering::Relaxed);
                }
            }

            if tx.read(b"RAMP_TIME_MS", &mut buf).await.is_ok() {
                let val = u16::from_le_bytes(buf);
                if val <= 5000 {
                    RAMP_TIME_MS.store(val, Ordering::Relaxed);
                }
            }
        }

        Self { db }
    }

    pub async fn tick_forever(&self) {
        loop {
            SAVE_SETTINGS_CHANNEL.wait().await;

            let mut tx = self.db.write_transaction().await;

            if let Err(e) = tx
                .write(
                    b"MAX_CURRENT_UA",
                    &MAX_CURRENT_UA.load(Ordering::Relaxed).to_le_bytes(),
                )
                .await
            {
                defmt::info!("max current write error: {}", Debug2Format(&e));
            }

            if let Err(e) = tx
                .write(
                    b"RAMP_TIME_MS",
                    &RAMP_TIME_MS.load(Ordering::Relaxed).to_le_bytes(),
                )
                .await
            {
                defmt::info!("ramp time write error: {}", Debug2Format(&e));
            }

            if let Err(e) = tx
                .write(
                    b"TARGET_LYE_LU",
                    &TARGET_LYE_LU.load(Ordering::Relaxed).to_le_bytes(),
                )
                .await
            {
                defmt::info!("target lye write error: {}", Debug2Format(&e));
            }

            let _ = tx.commit().await;
        }
    }
}
