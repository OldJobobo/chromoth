use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemporalKey {
    pub layer_id: String,
    pub width: u32,
    pub height: u32,
}

struct TemporalSlot {
    last_frame_index: u32,
    texture: Arc<wgpu::Texture>,
}

pub struct TemporalPool {
    slots: HashMap<TemporalKey, TemporalSlot>,
}

const MAX_TEMPORAL_SLOTS: usize = 12;

impl TemporalPool {
    pub fn new() -> Self {
        Self {
            slots: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.slots.clear();
    }

    pub fn get_sequential_prev(
        &self,
        layer_id: &str,
        width: u32,
        height: u32,
        frame_index: u32,
    ) -> Option<Arc<wgpu::Texture>> {
        let key = TemporalKey {
            layer_id: layer_id.to_string(),
            width,
            height,
        };
        let slot = self.slots.get(&key)?;
        if slot.last_frame_index.checked_add(1) == Some(frame_index) {
            Some(Arc::clone(&slot.texture))
        } else {
            None
        }
    }

    pub fn acquire_slot(
        &mut self,
        device: &wgpu::Device,
        layer_id: &str,
        width: u32,
        height: u32,
        frame_index: u32,
    ) -> Arc<wgpu::Texture> {
        let key = TemporalKey {
            layer_id: layer_id.to_string(),
            width,
            height,
        };
        if let Some(slot) = self.slots.get_mut(&key) {
            slot.last_frame_index = frame_index;
            return Arc::clone(&slot.texture);
        }
        if self.slots.len() >= MAX_TEMPORAL_SLOTS
            && let Some(oldest) = self.slots.keys().next().cloned()
        {
            self.slots.remove(&oldest);
        }
        let tex = Arc::new(device.create_texture(&wgpu::TextureDescriptor {
            label: Some("chromoth-temporal-history"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        }));
        self.slots.insert(
            key,
            TemporalSlot {
                last_frame_index: frame_index,
                texture: Arc::clone(&tex),
            },
        );
        tex
    }
}

impl Default for TemporalPool {
    fn default() -> Self {
        Self::new()
    }
}
