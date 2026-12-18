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

        this.windowSize = Math.max(1, Math.round(this.sampleRate * this.windowMs / 1000));
        this.hopSize = Math.max(1, Math.round(this.sampleRate * this.hopMs / 1000));

        this.audioContext = null;
        this.hannWindow = this.createHannWindow();
        this.frameWeightEpsilon = 1e-6;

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

    getAudioContext() {
        if (!this.audioContext) {
            const AudioContextClass = window.AudioContext || window.webkitAudioContext;
            if (!AudioContextClass) {
                throw new Error('Web Audio API is not available in this environment');
            }
            this.audioContext = new AudioContextClass({
                sampleRate: this.sampleRate
            });
        }
        return this.audioContext;
    }

    createHannWindow() {
        const window = new Float32Array(this.windowSize);
        if (this.windowSize <= 1) {
            window[0] = 1;
            return window;
        }
        for (let i = 0; i < this.windowSize; i++) {
            window[i] = 0.5 * (1 - Math.cos(2 * Math.PI * i / (this.windowSize - 1)));
        }
        return window;
    }

    overlapAdd(data, weights, startSample, frame) {
        for (let i = 0; i < frame.length; i++) {
            const idx = startSample + i;
            if (idx < 0 || idx >= data.length) continue;
            const weight = this.hannWindow[i];
            data[idx] += frame[i] * weight;
            weights[idx] += weight;
        }
    }

    async decode() {
        const audioContext = this.getAudioContext();

        // Calculate total duration
        let maxTime = 0;
        const frameDuration = this.windowMs / 1000;
        this.cosines.forEach(c => { maxTime = Math.max(maxTime, c.at + frameDuration); });
        this.bands.forEach(b => { maxTime = Math.max(maxTime, b.at + frameDuration); });

        const totalSamples = Math.max(1, Math.ceil(maxTime * this.sampleRate));
        const tonalData = new Float32Array(totalSamples);
        const tonalWeights = new Float32Array(totalSamples);
        const noiseData = new Float32Array(totalSamples);
        const noiseWeights = new Float32Array(totalSamples);

        // Synthesize each window
        for (const cosine of this.cosines) {
            this.synthesizeWindow(tonalData, tonalWeights, cosine);
        }

        // Add noise bands
        for (const band of this.bands) {
            this.addNoiseBand(noiseData, noiseWeights, band);
        }

        const audioBuffer = audioContext.createBuffer(1, totalSamples, this.sampleRate);
        const channelData = audioBuffer.getChannelData(0);
        for (let i = 0; i < totalSamples; i++) {
            let sample = 0;
            // Normalize by max(1, weight) to preserve Hann window fade-in/out at edges
            // where only one window contributes (weight < 1).
            const tonalWeight = Math.max(1, tonalWeights[i]);
            const noiseWeight = Math.max(1, noiseWeights[i]);
            if (tonalWeights[i] > this.frameWeightEpsilon) {
                sample += tonalData[i] / tonalWeight;
            }
            if (noiseWeights[i] > this.frameWeightEpsilon) {
                sample += noiseData[i] / noiseWeight;
            }
            channelData[i] = Math.max(-1, Math.min(1, sample));
        }

        return audioBuffer;
    }

    synthesizeWindow(data, weights, cosine) {
        const startSample = Math.round(cosine.at * this.sampleRate);
        const frame = new Float32Array(this.windowSize);
        const gain = Math.pow(10, cosine.gainOffsetDb / 20);

        for (const bin of cosine.bins) {
            const freq = bin.index * this.sampleRate / this.windowSize;
            const coeff = bin.coefficient / 32768.0; // Dequantize (assuming 16-bit quantization)

            for (let i = 0; i < this.windowSize; i++) {
                const t = (startSample + i) / this.sampleRate;
                frame[i] += coeff * gain * Math.cos(2 * Math.PI * freq * t);
            }
        }

        this.overlapAdd(data, weights, startSample, frame);
    }

    addNoiseBand(data, weights, band) {
        const startSample = Math.round(band.at * this.sampleRate);
        const frame = new Float32Array(this.windowSize);
        const gain = Math.pow(10, band.gainDb / 20);

        // A fixed random phase per bin keeps each component coherent across the window.
        const phases = band.envelope.map(() => Math.random() * 2 * Math.PI);

        band.envelope.forEach((bin, index) => {
            const freq = bin.index * this.sampleRate / this.windowSize;
            const phase = phases[index];

            for (let i = 0; i < this.windowSize; i++) {
                const t = (startSample + i) / this.sampleRate;
                frame[i] += bin.energy * gain * Math.sin(2 * Math.PI * freq * t + phase);
            }
        });

        this.overlapAdd(data, weights, startSample, frame);
    }

    // Play the decoded audio
    async play() {
        const audioContext = this.getAudioContext();
        if (audioContext.state === 'suspended') {
            await audioContext.resume();
        }
        const buffer = await this.decode();
        const source = audioContext.createBufferSource();
        source.buffer = buffer;
        source.connect(audioContext.destination);
        source.start(0);
        return source;
    }
}

// Auto-initialize on SVG click (for demo)
if (typeof document !== 'undefined') {
    document.addEventListener('DOMContentLoaded', () => {
        const svgElements = document.querySelectorAll('svg[data-qwen-code-audio="true"]');
        svgElements.forEach(svg => {
            svg.style.cursor = 'pointer';
            // Create decoder once per SVG element
            const decoder = new CodeAudioDecoder(svg);
            svg.addEventListener('click', async () => {
                await decoder.play();
            });
        });
    });
}

// Export for module usage
if (typeof module !== 'undefined' && module.exports) {
    module.exports = CodeAudioDecoder;
}
