//! Minimal async-friendly MCP2515 SPI CAN controller driver.
//!
//! Supports:
//! - 125 kbaud with 8 MHz or 16 MHz oscillators (selectable via [`OscFreq`])
//! - Receive all standard (11-bit) CAN frames via both RX buffers
//! - Transmit standard frames via TXB0
//! - Polling-based RX (check [`Mcp2515::receive`] in a loop)
//!
//! # Hardware connections (RP2040 SPI0, suggested)
//! | MCP2515 pin | RP2040 GPIO |
//! |---|---|
//! | SCK  | GP2 |
//! | SI (MOSI) | GP3 |
//! | SO (MISO) | GP4 |
//! | CS  | GP5 (software-controlled) |
//! | INT | GP0 (optional, not used in polling mode) |
//! | VDD | 3.3 V |
//! | GND | GND  |

#![allow(dead_code)] // driver constants kept for completeness / future use

use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiBus;

// ─── SPI instruction bytes ───────────────────────────────────────────────────

const CMD_RESET: u8       = 0xC0;
const CMD_READ: u8        = 0x03;
const CMD_WRITE: u8       = 0x02;
const CMD_BIT_MODIFY: u8  = 0x05;
const CMD_READ_STATUS: u8 = 0xA0;
const CMD_LOAD_TX0: u8    = 0x40; // Load TXB0 starting at SIDH
const CMD_RTS_TX0: u8     = 0x81; // Request-to-send TXB0

// ─── Register addresses ───────────────────────────────────────────────────────

const REG_CANSTAT: u8  = 0x0E;
const REG_CANCTRL: u8  = 0x0F;
const REG_CNF3: u8     = 0x28;
const REG_CNF2: u8     = 0x29;
const REG_CNF1: u8     = 0x2A;
const REG_CANINTE: u8  = 0x2B;
const REG_CANINTF: u8  = 0x2C;
const REG_EFLG: u8     = 0x2D;
const REG_TEC: u8      = 0x1C;
const REG_REC: u8      = 0x1D;
// TXB0
const REG_TXB0CTRL: u8 = 0x30;
const REG_TXB0SIDH: u8 = 0x31;
// RXB0
const REG_RXB0CTRL: u8 = 0x60;
const REG_RXB0SIDH: u8 = 0x61;
// RXB1
const REG_RXB1CTRL: u8 = 0x70;
const REG_RXB1SIDH: u8 = 0x71;

// CANCTRL mode bits [7:5]
const MODE_NORMAL: u8 = 0x00;
const MODE_CONFIG: u8 = 0x80;
const TXREQ: u8 = 0x08; // TXBnCTRL bit 3
const ABAT: u8 = 0x10;  // CANCTRL abort-all-transmissions bit

// CANINTF flags
const INTF_RX0IF: u8 = 0x01;
const INTF_RX1IF: u8 = 0x02;

// ─── Bit timing constants ────────────────────────────────────────────────────
//
// 125 kbaud, 16 TQ per bit, sample point at 75%:
//   Sync=1  PropSeg=3  PS1=8  PS2=4  total=16
//   Sample point = (1+3+8)/16 = 75 %
//
// CNF1 = 0x00___ BRP  with SJW=1 TQ (bits 7-6 = 00)
// CNF2 = BTLMODE(1) | SAM(0) | PHSEG1(7→0b111) | PRSEG(2→0b010) = 0xBA
// CNF3 = PHSEG2(3→0b011) = 0x03

/// Select the MCP2515 oscillator frequency.
#[derive(Clone, Copy)]
pub enum OscFreq {
    /// 8 MHz crystal → BRP=1  → CNF1 = 0x01
    Mhz8,
    /// 16 MHz crystal → BRP=3 → CNF1 = 0x03
    Mhz16,
}

impl OscFreq {
    const fn cnf1(self) -> u8 {
        match self {
            Self::Mhz8  => 0x01,
            Self::Mhz16 => 0x03,
        }
    }
}

// CNF2/CNF3 are the same for both oscillator frequencies (only BRP differs)
const CNF2_125K: u8 = 0xBA;
const CNF3_125K: u8 = 0x03;

// ─── Error type ──────────────────────────────────────────────────────────────

#[derive(Debug)]
pub enum Mcp2515Error<E> {
    Spi(E),
    ModeTimeout,
    TxBusy,
}

// ─── Driver ──────────────────────────────────────────────────────────────────

/// MCP2515 CAN controller driver.
///
/// `SPI` must implement [`SpiBus<u8>`] (blocking full-duplex).
/// `CS`  must implement [`OutputPin`].
pub struct Mcp2515<SPI, CS> {
    spi: SPI,
    cs:  CS,
}

impl<SPI, CS> Mcp2515<SPI, CS>
where
    SPI: SpiBus<u8>,
    CS: OutputPin,
{
    pub fn new(spi: SPI, cs: CS) -> Self {
        Self { spi, cs }
    }

    /// Initialise the MCP2515 for 125 kbaud reception.
    ///
    /// Call this once after power-on (add a short delay first if the chip
    /// needs time to stabilise).
    pub fn init(&mut self, osc: OscFreq) -> Result<(), Mcp2515Error<SPI::Error>> {
        // 1 – Reset: puts chip into Config mode automatically
        self.cmd_reset()?;

        // 2 – Verify Config mode (CANSTAT[7:5] = 0b100)
        let mut attempts = 0u8;
        loop {
            let stat = self.read_reg(REG_CANSTAT)?;
            if (stat >> 5) == 0b100 { break; }
            attempts += 1;
            if attempts > 20 { return Err(Mcp2515Error::ModeTimeout); }
        }

        // 3 – Set bit rate: 125 kbaud
        self.write_reg(REG_CNF1, osc.cnf1())?;
        self.write_reg(REG_CNF2, CNF2_125K)?;
        self.write_reg(REG_CNF3, CNF3_125K)?;

        // 4 – RX buffers: accept ALL messages (no filtering)
        //     RXBnCTRL bits[6:5] = 11 → receive any message
        //     BUKT (bit 2) on RXB0: roll over into RXB1 when RXB0 is full
        self.write_reg(REG_RXB0CTRL, 0x64)?;
        self.write_reg(REG_RXB1CTRL, 0x60)?;

        // 5 – Enable RX interrupts (optional but useful for status checking)
        self.write_reg(REG_CANINTE, INTF_RX0IF | INTF_RX1IF)?;

        // 6 – Switch to Normal mode
        self.bit_modify(REG_CANCTRL, 0xE0, MODE_NORMAL)?;

        // 7 – Verify Normal mode
        let mut attempts = 0u8;
        loop {
            let stat = self.read_reg(REG_CANSTAT)?;
            if (stat >> 5) == 0b000 { break; }
            attempts += 1;
            if attempts > 20 { return Err(Mcp2515Error::ModeTimeout); }
        }

        Ok(())
    }

    /// Poll for a received CAN frame.
    ///
    /// Returns `Some(frame)` when a frame is available in either RX buffer,
    /// or `None` if no frame is ready.  Only standard (11-bit ID) frames are
    /// returned; extended frames are silently discarded.
    pub fn receive(&mut self) -> Result<Option<crate::protocol::CanFrame>, Mcp2515Error<SPI::Error>> {
        let intf = self.read_reg(REG_CANINTF)?;

        if intf & INTF_RX0IF != 0 {
            let frame = self.read_rxb(REG_RXB0SIDH)?;
            // Clear RX0IF
            self.bit_modify(REG_CANINTF, INTF_RX0IF, 0x00)?;
            return Ok(frame);
        }
        if intf & INTF_RX1IF != 0 {
            let frame = self.read_rxb(REG_RXB1SIDH)?;
            self.bit_modify(REG_CANINTF, INTF_RX1IF, 0x00)?;
            return Ok(frame);
        }
        Ok(None)
    }

    /// Transmit a standard CAN frame via TXB0.
    ///
    /// `id`   – 11-bit CAN ID  
    /// `data` – up to 8 bytes of payload
    pub fn transmit(&mut self, id: u32, data: &[u8]) -> Result<(), Mcp2515Error<SPI::Error>> {
        // A previous frame still pending means nobody ACKed it (bus fault /
        // wrong bitrate / missing DU).  Abort it so the new frame is loaded
        // cleanly instead of corrupting a buffer that is being sent.
        let ctrl = self.read_reg(REG_TXB0CTRL)?;
        if ctrl & TXREQ != 0 {
            self.bit_modify(REG_CANCTRL, ABAT, ABAT)?;
            self.bit_modify(REG_CANCTRL, ABAT, 0)?;
            return Err(Mcp2515Error::TxBusy);
        }
        let dlc = data.len().min(8) as u8;
        let sidh = (id >> 3) as u8;
        let sidl = ((id & 0x07) as u8) << 5; // standard frame: IDE=0, SRR=0

        // Use LOAD TX BUFFER 0 (starts at TXB0SIDH = 0x31)
        let mut buf = [0u8; 14]; // CMD + SIDH + SIDL + EID8 + EID0 + DLC + 8 data bytes
        buf[0] = CMD_LOAD_TX0;
        buf[1] = sidh;
        buf[2] = sidl;
        buf[3] = 0x00; // EID8 – not used for standard frames
        buf[4] = 0x00; // EID0
        buf[5] = dlc;
        buf[6..6 + dlc as usize].copy_from_slice(&data[..dlc as usize]);

        self.cs_low();
        self.spi
            .write(&buf[..6 + dlc as usize])
            .map_err(Mcp2515Error::Spi)?;
        self.cs_high();

        // Request to send TXB0
        self.cs_low();
        self.spi.write(&[CMD_RTS_TX0]).map_err(Mcp2515Error::Spi)?;
        self.cs_high();

        Ok(())
    }

    /// Bus diagnostics: (TEC, REC, EFLG, TXB0CTRL).
    pub fn diagnostics(&mut self) -> Result<(u8, u8, u8, u8), Mcp2515Error<SPI::Error>> {
        let tec = self.read_reg(REG_TEC)?;
        let rec = self.read_reg(REG_REC)?;
        let eflg = self.read_reg(REG_EFLG)?;
        let txb0 = self.read_reg(REG_TXB0CTRL)?;
        // Clear RX overflow flags (RX0OVR/RX1OVR) so new overflows are visible.
        if eflg & 0xC0 != 0 {
            self.bit_modify(REG_EFLG, 0xC0, 0x00)?;
        }
        Ok((tec, rec, eflg, txb0))
    }

    // ── Low-level helpers ────────────────────────────────────────────────────

    fn cmd_reset(&mut self) -> Result<(), Mcp2515Error<SPI::Error>> {
        self.cs_low();
        let r = self.spi.write(&[CMD_RESET]).map_err(Mcp2515Error::Spi);
        self.cs_high();
        r
    }

    fn read_reg(&mut self, reg: u8) -> Result<u8, Mcp2515Error<SPI::Error>> {
        let mut buf = [CMD_READ, reg, 0x00];
        self.cs_low();
        let r = self
            .spi
            .transfer_in_place(&mut buf)
            .map_err(Mcp2515Error::Spi);
        self.cs_high();
        r.map(|_| buf[2])
    }

    fn write_reg(&mut self, reg: u8, val: u8) -> Result<(), Mcp2515Error<SPI::Error>> {
        self.cs_low();
        let r = self
            .spi
            .write(&[CMD_WRITE, reg, val])
            .map_err(Mcp2515Error::Spi);
        self.cs_high();
        r
    }

    /// Bit-modify: atomically mask & write bits in a register.
    fn bit_modify(
        &mut self,
        reg: u8,
        mask: u8,
        data: u8,
    ) -> Result<(), Mcp2515Error<SPI::Error>> {
        self.cs_low();
        let r = self
            .spi
            .write(&[CMD_BIT_MODIFY, reg, mask, data])
            .map_err(Mcp2515Error::Spi);
        self.cs_high();
        r
    }

    /// Read a complete RX buffer starting at `sidh_reg` (RXBnSIDH).
    /// Returns `None` for extended frames (IDE bit set).
    fn read_rxb(
        &mut self,
        sidh_reg: u8,
    ) -> Result<Option<crate::protocol::CanFrame>, Mcp2515Error<SPI::Error>> {
        // Sequential read: SIDH, SIDL, EID8, EID0, DLC, D0..D7 = 13 bytes
        // Prepend READ command + address; total = 2 + 13 = 15 bytes
        let mut buf = [0u8; 15];
        buf[0] = CMD_READ;
        buf[1] = sidh_reg;

        self.cs_low();
        let r = self
            .spi
            .transfer_in_place(&mut buf)
            .map_err(Mcp2515Error::Spi);
        self.cs_high();
        r?;

        // buf[2] = SIDH, buf[3] = SIDL, buf[4]=EID8, buf[5]=EID0, buf[6]=DLC, buf[7..] = data
        let sidh = buf[2];
        let sidl = buf[3];

        // Discard extended frames (IDE = SIDL bit 3)
        if sidl & 0x08 != 0 {
            return Ok(None);
        }

        let id = ((sidh as u32) << 3) | ((sidl as u32) >> 5);
        let dlc = buf[6] & 0x0F;
        let mut data = [0u8; 8];
        let len = dlc.min(8) as usize;
        data[..len].copy_from_slice(&buf[7..7 + len]);

        Ok(Some(crate::protocol::CanFrame { id, dlc, data }))
    }

    #[inline(always)]
    fn cs_low(&mut self) {
        let _ = self.cs.set_low();
    }

    #[inline(always)]
    fn cs_high(&mut self) {
        let _ = self.cs.set_high();
    }
}
