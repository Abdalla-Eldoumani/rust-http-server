//! CPU, memory and disks of the machine the server runs on. Only admins get to see it.

use crate::error::{AppError, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::Arc;
use sysinfo::{Disks, Pid, ProcessesToUpdate, System};
use time::OffsetDateTime;

#[derive(Debug, Clone, Serialize)]
pub struct ResourceUsage {
    pub cpu_usage_percent: f32,
    pub cpu_count: usize,
    pub load_average: Option<[f64; 3]>,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub memory_usage_percent: f64,
    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskUsage {
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub usage_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub cpu_usage_percent: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemMetrics {
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
    pub resource_usage: ResourceUsage,
    pub disk_usage: Vec<DiskUsage>,
    pub current_process: Option<ProcessInfo>,
}

#[derive(Clone)]
pub struct SystemMonitor {
    system: Arc<Mutex<System>>,
}

impl SystemMonitor {
    pub fn new() -> Result<Self> {
        let monitor = Self {
            system: Arc::new(Mutex::new(System::new().map_err(unavailable)?)),
        };
        // CPU use is measured between two looks, so this is the first of them.
        monitor.system.lock().refresh_cpu_usage();
        Ok(monitor)
    }

    pub fn collect_metrics(&self) -> Result<SystemMetrics> {
        let pid = Pid::from_u32(std::process::id());
        let mut system = self.system.lock();
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);

        let disks = Disks::new_with_refreshed_list().map_err(unavailable)?;
        Ok(SystemMetrics {
            timestamp: OffsetDateTime::now_utc(),
            resource_usage: ResourceUsage {
                cpu_usage_percent: system.global_cpu_usage(),
                cpu_count: system.cpus().len(),
                load_average: System::load_average()
                    .ok()
                    .map(|load| [load.one, load.five, load.fifteen]),
                memory_used_bytes: system.used_memory(),
                memory_total_bytes: system.total_memory(),
                memory_usage_percent: percent(system.used_memory(), system.total_memory()),
                swap_used_bytes: system.used_swap(),
                swap_total_bytes: system.total_swap(),
            },
            disk_usage: disks
                .iter()
                .map(|disk| DiskUsage {
                    mount_point: disk.mount_point().to_string_lossy().into_owned(),
                    total_bytes: disk.total_space(),
                    available_bytes: disk.available_space(),
                    usage_percent: percent(
                        disk.total_space().saturating_sub(disk.available_space()),
                        disk.total_space(),
                    ),
                })
                .collect(),
            current_process: system.process(pid).map(|process| ProcessInfo {
                pid: pid.as_u32(),
                cpu_usage_percent: process.cpu_usage(),
                memory_bytes: process.memory(),
            }),
        })
    }

    pub fn check_resource_alerts(metrics: &SystemMetrics) -> Vec<String> {
        let mut alerts = Vec::new();
        let usage = &metrics.resource_usage;
        if usage.cpu_usage_percent > 90.0 {
            alerts.push(format!("CPU at {:.0}%", usage.cpu_usage_percent));
        }
        if usage.memory_usage_percent > 90.0 {
            alerts.push(format!("Memory at {:.0}%", usage.memory_usage_percent));
        }
        for disk in metrics
            .disk_usage
            .iter()
            .filter(|disk| disk.usage_percent > 90.0)
        {
            alerts.push(format!(
                "Disk {} at {:.0}%",
                disk.mount_point, disk.usage_percent
            ));
        }
        alerts
    }
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

fn unavailable(error: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("system information: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_this_machine_and_says_when_something_is_nearly_full() {
        let mut metrics = SystemMonitor::new().unwrap().collect_metrics().unwrap();
        assert!(metrics.resource_usage.memory_total_bytes > 0);
        assert!(metrics.current_process.as_ref().unwrap().memory_bytes > 0);

        metrics.resource_usage.cpu_usage_percent = 12.0;
        metrics.resource_usage.memory_usage_percent = 95.0;
        metrics.disk_usage = vec![DiskUsage {
            mount_point: "/data".into(),
            total_bytes: 100,
            available_bytes: 4,
            usage_percent: 96.0,
        }];
        assert_eq!(
            SystemMonitor::check_resource_alerts(&metrics),
            ["Memory at 95%", "Disk /data at 96%"]
        );
    }
}
