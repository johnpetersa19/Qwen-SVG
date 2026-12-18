/**
 * Qwen-SVG CodeAudio Decoder
 * 
 * Reconstructs audio waveform from cosine coefficients and noise bands.
 * Based on the C-DCT (Modified Discrete Cosine Transform) encoding.
 * 
 * Usage:
 *   const decoder = new CodeAudioDecoder(svgElement);
 *   const audioBuffer = await decoder.decode();
 *   // Play with Web Audio API
 */

class CodeAudioDecoder {
    constructor(svgElement) {
        this.svg = svgElement;
        this.sampleRate = parseInt(svgElement.getAttribute('data-qwen-sample-rate') || '16000');
        this.windowMs = parseFloat(svgElement.getAttribute('data-qwen-window-ms') || '64');
        this.hopMs = parseFloat(svgElement.getAttribute('data-qwen-hop-ms') || '32');
        
        this.windowSize = Math.round(this.sampleRate * this.windowMs / 1000);
        this.hopSize = Math.round(this.sampleRate * this.hopMs / 1000);
        
        this.cosines = [];
        this.bands = [];
        
        this.parseSvg();
    }
    
    parseSvg() {
        // Parse cosine windows
        const cosineElements = this.svg.querySelectorAll('cosine');
        cosineElements.forEach(el => {
            const at = this.parseTime(el.getAttribute('at'));
            const gainOffsetDb = parseFloat(el.getAttribute('gainOffsetDb') || '0');
            const binsStr = el.getAttribute('bins') || '';
            
            const bins = binsStr.split(' ').filter(s => s).map(pair => {
                const [index, coeff] = pair.split(':');
                return { index: parseInt(index), coefficient: parseInt(coeff) };
            });
            
            this.cosines.push({ at, gainOffsetDb, bins });
        });
        
        // Parse band windows
        const bandElements = this.svg.querySelectorAll('band');
        bandElements.forEach(el => {
            const at = this.parseTime(el.getAttribute('at'));
            const gainDb = parseFloat(el.getAttribute('gainDb') || '0');
            const envelopeStr = el.getAttribute('envelope') || '';
            
            const envelope = envelopeStr.split(' ').filter(s => s).map(pair => {
                const [index, energy] = pair.split(':');
                return { index: parseInt(index), energy: parseFloat(energy) };
            });
            
            this.bands.push({ at, gainDb, envelope });
        });
        
        // Sort by time
        this.cosines.sort((a, b) => a.at - b.at);
        this.bands.sort((a, b) => a.at - b.at);
    }
    
    parseTime(str) {
        if (!str) return 0;
        if (str.endsWith('ms')) return parseFloat(str) / 1000;
        if (str.endsWith('s')) return parseFloat(str);
        if (str.endsWith('min')) return parseFloat(str) * 60;
        if (str.endsWith('h')) return parseFloat(str) * 3600;
        return parseFloat(str);
    }
    
    async decode() {
        const audioContext = new (window.AudioContext || window.webkitAudioContext)({
            sampleRate: this.sampleRate
        });
        
        // Calculate total duration
        let maxTime = 0;
        this.cosines.forEach(c => { maxTime = Math.max(maxTime, c.at + this.windowMs / 1000); });
        this.bands.forEach(b => { maxTime = Math.max(maxTime, b.at + this.windowMs / 1000); });
        
        const totalSamples = Math.ceil(maxTime * this.sampleRate);
        const audioBuffer = audioContext.createBuffer(1, totalSamples, this.sampleRate);
        const channelData = audioBuffer.getChannelData(0);
        
        // Synthesize each window
        for (const cosine of this.cosines) {
            this.synthesizeWindow(channelData, cosine);
        }
        
        // Add noise bands
        for (const band of this.bands) {
            this.addNoiseBand(channelData, band);
        }
        
        return audioBuffer;
    }
    
    synthesizeWindow(channelData, cosine) {
        const startSample = Math.round(cosine.at * this.sampleRate);
        const windowSize = this.windowSize;
        const halfWindow = windowSize / 2;
        
        // Create window function (Hann window)
        const window = new Float32Array(windowSize);
        for (let i = 0; i < windowSize; i++) {
            window[i] = 0.5 * (1 - Math.cos(2 * Math.PI * i / (windowSize - 1)));
        }
        
        // Synthesize cosine components
        const gain = Math.pow(10, cosine.gainOffsetDb / 20);
        
        for (const bin of cosine.bins) {
            const freq = bin.index * this.sampleRate / windowSize;
            const coeff = bin.coefficient / 32768.0; // Dequantize (assuming 16-bit quantization)
            
            for (let i = 0; i < windowSize; i++) {
                const t = (startSample + i) / this.sampleRate;
                const sample = coeff * gain * Math.cos(2 * Math.PI * freq * t) * window[i];
                const idx = startSample + i;
                if (idx < channelData.length) {
                    channelData[idx] += sample;
                }
            }
        }
    }
    
    addNoiseBand(channelData, band) {
        const startSample = Math.round(band.at * this.sampleRate);
        const windowSize = this.windowSize;
        const gain = Math.pow(10, band.gainDb / 20);
        
        // Generate noise with spectral envelope
        for (let i = 0; i < windowSize; i++) {
            let sample = 0;
            for (const bin of band.envelope) {
                const freq = bin.index * this.sampleRate / windowSize;
                const phase = Math.random() * 2 * Math.PI;
                sample += bin.energy * Math.sin(2 * Math.PI * freq * (startSample + i) / this.sampleRate + phase);
            }
            const idx = startSample + i;
            if (idx < channelData.length) {
                channelData[idx] += sample * gain;
            }
        }
    }
    
    // Play the decoded audio
    async play() {
        const buffer = await this.decode();
        const audioContext = new (window.AudioContext || window.webkitAudioContext)({
            sampleRate: this.sampleRate
        });
        const source = audioContext.createBufferSource();
        source.buffer = buffer;
        source.connect(audioContext.destination);
        source.start(0);
        return source;
    }
}

// Auto-initialize on SVG click (for demo)
document.addEventListener('DOMContentLoaded', () => {
    const svgElements = document.querySelectorAll('svg[data-qwen-code-audio="true"]');
    svgElements.forEach(svg => {
        svg.style.cursor = 'pointer';
        svg.addEventListener('click', async () => {
            const decoder = new CodeAudioDecoder(svg);
            await decoder.play();
        });
    });
});

// Export for module usage
if (typeof module !== 'undefined' && module.exports) {
    module.exports = CodeAudioDecoder;
}