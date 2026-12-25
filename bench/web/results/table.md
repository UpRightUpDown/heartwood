# Kernels in WebAssembly

Made by `table.mjs` from `results.json`. Node v22.24.0 with V8 12.4.254.21-node.57, on Intel(R) Xeon(R) Processor @ 2.80GHz. Times are milliseconds, and each is the median of the calls after the first one.

The computer was a virtual one that shares its processor, and its speed changed during the hours of the run. Heartwood ran at the start and at the end, and its rows are the slower ones of the two, which differ by up to a factor of two. So a ratio below 2 or 3 says little.

An empty cell was not measured. "–" stands for something that the kernel or its package cannot do, "failed" for an error or a crash, and ✗ for a wrong volume. The kernels with a star work on triangles, with 128 segments to a circle, so they do a smaller job.

## After warm-up

| Case | Heartwood | OCCT 8, occt-wasm | OCCT 7, opencascade.js | OCCT 8, libcascade | Margo | brepkit | solidcore, formcad | Golf | springrep | truck | Manifold* | JSCAD* |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| C1 | 0.144 | 5.71 | 38.7 | 4.59 | 7.05 | 4.02 | 8.28 | 6.30 | 1.07 | failed | 5.22 | 15.2 |
| C2 | 0.370 | 6.83 | 59.0 | 8.72 | 3.53 | 7.46 | 12.8 | 13.8 | 1.82 | failed | 0.324 | 0.328 |
| C3 | 0.339 | 4.05 | 33.6 | 3.49 | 3.67 | 5.41 | 10.7 | 16.6 | 1.28 | failed | 0.328 | 0.282 |
| C4/N4/multi | 0.973 | 40.6 | 294 | 42.6 | 402 | 48.3 | 173 | 151 | 8.41 | – | 79.0 | 3034 |
| C4/N10/seq | 12.2 | 2552 | > 60 s | 2756 | > 60 s | 2623 | 3206 | 4185 | 652 | failed | 11475 | > 60 s |
| C4/N10/multi | 4.54 | 229 | 2057 | 290 | > 60 s | 219 | 2115 | 439 | 61.2 | – | 1016 | > 60 s |
| C4/N32/multi | 114 | 3353 | > 60 s | 3769 | > 60 s | 798 | > 60 s | 5501 | 3636 | – | 14926 | > 60 s |
| C5 | 2.09 | 987 | > 60 s | 623 | > 60 s | 384 | > 60 s | 1034 | 358 | – | 841 |  |
| C6/common | 0.389 | 17.4 | 86.0 | 22.5 | 151 | 11.5 | 33.4 | 19.0 | 5.06 | failed | 8.49 | 64.9 |
| C6/fuse | 0.224 | 17.5 | 119 | 20.9 | 188 | 15.0 | 23.7 | 27.2 | 4.69 | failed | 12.0 | 170 |
| C7 | 0.688 | 51.1 | 710 ✗ | 82.6 ✗ | 95.3 | 14.9 | 56.7 | 77.3 | 38.5 | failed | 7.55 | 187 |
| C8/sphere-box | 0.292 | 12.0 | 90.8 | 11.6 | 3.18 | 7.85 | 36.8 | 8.40 | 1.53 | failed | 14.5 | 6181 |
| C8/sphere+sphere | 0.188 | 18.2 | 99.1 | 23.9 | 1.25 | 8.74 | 187 | 26.8 | 0.887 | failed | 34.2 |  |
| C8/cone-cylinder | 0.659 | 81.8 | 660 | 87.6 | 53.4 | 20.4 | 47.4 | 41.6 | 58.2 | failed | 12.0 | 140 |
| C8/torus-box | 0.195 | 5.64 | 43.1 | 8.13 | 3.50 | 7.08 | 48.9 | 51.0 | 0.974 | failed | – | – |
| C9/L2/multi | 24.9 | 402 | 4995 | 758 | 1567 | 380 | 1337 | 1007 | 191 | – | 43.7 | 62.2 |
| C9/L3/multi | 396 | 17412 | > 60 s | > 60 s | > 60 s | > 60 s | > 60 s | > 60 s | 20765 | – | 1069 |  |
| C10/coincident-wall | 0.182 | 10.5 | 48.7 | 9.09 | failed | 21.2 | 22.1 | 13.1 | 3.66 | failed | 25.9 | 54.4 |
| C23/H50/build | 7.05 | 806 | 7821 | 634 | 3301 | 587 | 1023 | 1622 | 436 | failed | 2021 |  |
| C23/H200/build | 24.3 | 13699 | > 60 s | 8956 | > 60 s | 7966 | 13553 | > 60 s | 3556 | failed | > 60 s |  |
| C26/grid3 | 7.74 | 97.8 | 593 | 96.0 | 136 | 181 | 313 | 690 | 47.5 | – | 16.4 | 1.70 |
| C26/wall6 | 16.2 | 121 | 768 | 137 | 234 | 251 | 476 | 841 | 107 | – | 14.9 | 2.52 |
| C15/plate32 | 28.7 | > 60 s | > 60 s | > 60 s | > 60 s | 705 | > 60 s | > 60 s | 2112 | – | – | – |
| C15/ball | 2.75 | 86.1 | 318 | 94.5 | 247 | 82.6 | 86.0 | 376 | 49.1 | failed | – | – |
| C15/ring | 2.52 | 111 | 679 | 125 | 177 | 52.8 | 63.0 | 405 | 51.8 | failed | – | – |
| C16/mass/plate32 | 0.647 | 231 | > 60 s | 216 | > 60 s | 298 | > 60 s | 1127 | 107 | – | 6.93 |  |
| C17/export | 9.65 | 1845 | > 60 s | 1999 | > 60 s | 41.5 | > 60 s | 50.5 | 99.5 | – | – | – |
| C17/import | 88.7 | 7456 | > 60 s | 7843 | 422 | 300 | > 60 s | 1241 | 459 | – | – | – |
| C21/menger2 | 1.80 | 91.9 | – | 73.0 | – | 0.434 | – | – | 96.7 | – | – | – |
| C27/read/wavy-5 | 13.2 | 39.9 | 254 | 43.7 | 11.7 | 3.86 | failed | 158 | 123 | – | – | – |
| C27/read/wavy-6 | 13.3 | 61.3 | 221 | 61.8 | 11.5 | 3.78 | failed | 186 | 203 | – | – | – |
| C27/write/wavy-5 | 9.02 | 23.7 | 43.2 | 22.1 | 4.88 | 1.39 | failed | 1.41 |  |  | – | – |
| C27/write/wavy-6 | 9.27 | 18.8 | 54.3 | 21.6 | 4.88 | 1.37 | failed | 1.67 |  |  | – | – |

## How many times longer than Heartwood

| Kernel | Cases that both do | After warm-up, mean | Least | First call, mean | Least |
| --- | ---: | ---: | ---: | ---: | ---: |
| OCCT 8, occt-wasm | 32 | 39.7 | 2.02 | 10.8 | 2.17 |
| OCCT 7, opencascade.js | 23 | 152 | 4.79 | 13.2 | 3.21 |
| OCCT 8, libcascade | 31 | 41.7 | 2.33 | 9.96 | 1.91 |
| Margo | 22 | 22.3 | 0.527 | 4.17 | 0.553 |
| brepkit | 32 | 15.9 | 0.148 | 7.14 | 0.201 |
| solidcore, formcad | 21 | 101 | 25.0 | 14.7 | 3.81 |
| Golf | 29 | 49.9 | 0.156 | 9.91 | 0.173 |
| springrep | 31 | 19.0 | 3.79 |  |  |
| truck |  |  |  |  |  |
| Manifold* | 21 | 25.0 | 0.876 | 3.66 | 0.207 |
| JSCAD* | 13 | 41.1 | 0.156 | 4.65 | 0.202 |

The means are geometric.

## The first call

| Case | Heartwood | OCCT 8, occt-wasm | OCCT 7, opencascade.js | OCCT 8, libcascade | Margo | brepkit | solidcore, formcad | Golf | Manifold* | JSCAD* |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| C1 | 20.0 | 112 | 132 | 97.6 | 69.7 | 167 | 160 | 155 | 17.1 | 75.1 |
| C2 | 30.8 | 80.4 | 146 | 83.2 | 29.0 | 197 | 187 | 95.7 | 7.04 | 7.25 |
| C3 | 32.2 | 69.9 | 112 | 61.6 | 31.5 | 203 | 182 | 140 | 6.68 | 6.51 |
| C4/N4/multi | 53.5 | 125 | 505 | 154 | 655 | 296 | 434 | 251 | 115 | 3827 |
| C4/N10/seq | 64.0 | 2962 | > 60 s | 2756 | > 60 s | 3546 | 2858 | 6091 | 11670 | > 60 s |
| C4/N10/multi | 50.4 | 553 | 2783 | 614 | > 60 s | 521 | 2925 | 889 | 851 | > 60 s |
| C4/N32/multi | 178 | 3669 | > 60 s | 4777 | > 60 s | 1839 | > 60 s | 6358 | 18900 | > 60 s |
| C5 | 2.88 | 772 | > 60 s | 601 | > 60 s | 566 | > 60 s | 742 | 1525 |  |
| C6/common | 28.8 | 108 | 365 | 127 | 379 | 162 | 184 | 114 | 27.1 | 112 |
| C6/fuse | 26.7 | 107 | 225 | 153 | 318 | 146 | 224 | 144 | 37.4 | 326 |
| C7 | 26.1 | 235 | 698 ✗ | 249 ✗ | 278 | 182 | 321 | 183 | 22.1 | 339 |
| C8/sphere-box | 21.4 | 134 | 157 | 107 | 44.2 | 146 | 239 | 129 | 41.0 | 4377 |
| C8/sphere+sphere | 21.6 | 153 | 216 | 137 | 30.7 | 228 | 473 | 144 | 72.7 |  |
| C8/cone-cylinder | 27.8 | 237 | 788 | 249 | 202 | 185 | 197 | 139 | 32.7 | 273 |
| C8/torus-box | 29.1 | 85.3 | 157 | 88.9 | 48.6 | 229 | 255 | 160 | – | – |
| C9/L2/multi | 78.7 | 632 | 5529 | 1106 | 1787 | 1051 | 1796 | 2269 | 72.2 | 93.2 |
| C9/L3/multi | 562 | 20548 | > 60 s | > 60 s | > 60 s | > 60 s | > 60 s | > 60 s | 969 |  |
| C10/coincident-wall | 1.19 | 27.5 | 71.0 | 21.2 | failed | 55.5 | 76.0 | 17.3 | 34.7 | 97.2 |
| C23/H50/build | 58.8 | 1082 | 6776 | 868 | 3537 | 1931 | 1170 | 2355 | 3061 |  |
| C23/H200/build | 68.1 | 14194 | > 60 s | 9077 | > 60 s | 9791 | 16449 | > 60 s | > 60 s |  |
| C26/grid3 | 39.9 | 259 | 736 | 209 | 257 | 424 | 489 | 1603 | 38.7 | 19.4 |
| C26/wall6 | 40.6 | 339 | 956 | 275 | 411 | 949 | 842 | 2195 | 38.9 | 25.6 |
| C15/plate32 | 76.7 | > 60 s | > 60 s | > 60 s | > 60 s | 1158 | > 60 s | > 60 s | – | – |
| C15/ball | 39.0 | 114 | 425 | 134 | 388 | 106 | 148 | 442 | – | – |
| C15/ring | 20.9 | 126 | 493 | 234 | 387 | 86.6 | 173 | 497 | – | – |
| C16/mass/plate32 | 3.57 | 430 | > 60 s | 218 | > 60 s | 526 | > 60 s | 911 | 8.37 |  |
| C17/export | 29.2 | 2156 | > 60 s | 2031 | > 60 s | 100 | > 60 s | 54.7 | – | – |
| C17/import | 184 | 8290 | > 60 s | 10300 | 704 | 321 | > 60 s | 1801 | – | – |
| C21/menger2 | 5.18 | 83.4 | – | 113 | – | 2.44 | – | – | – | – |
| C27/read/wavy-5 | 96.5 | 359 | 645 | 218 | 76.2 | 49.3 | failed | 342 | – | – |
| C27/read/wavy-6 | 74.4 | 235 | 573 | 251 | 69.7 | 48.6 | failed | 395 | – | – |
| C27/write/wavy-5 | 20.7 | 88.6 | 77.5 | 73.0 | 15.4 | 7.14 | failed | 8.57 | – | – |
| C27/write/wavy-6 | 27.4 | 117 | 87.9 | 57.6 | 15.1 | 5.51 | failed | 4.73 | – | – |

## Triangles

How many triangles each mesh has. All kernels got the same options, and one that needs fewer triangles to keep them leaves less for a page to draw. Read the times of C15 together with this.

| Case | Heartwood | OCCT 8, occt-wasm | OCCT 7, opencascade.js | OCCT 8, libcascade | Margo | brepkit | solidcore, formcad | Golf | springrep | truck | Manifold* | JSCAD* |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| C15/plate32 | 163852 |  |  |  |  | 163852 |  |  | 163852 |  |  |  |
| C15/ball | 6594 | 9000 | 8954 | 8954 | 19082 | 34254 | 14208 | 9832 | 10354 |  |  |  |
| C15/ring | 9848 | 9456 | 9456 | 9456 | 16514 | 36998 | 10364 | 9748 | 9878 |  |  |  |

## Where Heartwood is slower or less than twice as fast

| Case | Kernel | Its time | Heartwood | Times Heartwood |
| --- | ---: | ---: | ---: | ---: |
| C2 | Manifold* | 0.324 | 0.370 | 0.876 |
| C2 | JSCAD* | 0.328 | 0.370 | 0.885 |
| C3 | Manifold* | 0.328 | 0.339 | 0.966 |
| C3 | JSCAD* | 0.282 | 0.339 | 0.831 |
| C9/L2/multi | Manifold* | 43.7 | 24.9 | 1.75 |
| C26/grid3 | JSCAD* | 1.70 | 7.74 | 0.219 |
| C26/wall6 | Manifold* | 14.9 | 16.2 | 0.923 |
| C26/wall6 | JSCAD* | 2.52 | 16.2 | 0.156 |
| C21/menger2 | brepkit | 0.434 | 1.80 | 0.240 |
| C27/read/wavy-5 | Margo | 11.7 | 13.2 | 0.885 |
| C27/read/wavy-5 | brepkit | 3.86 | 13.2 | 0.292 |
| C27/read/wavy-6 | Margo | 11.5 | 13.3 | 0.862 |
| C27/read/wavy-6 | brepkit | 3.78 | 13.3 | 0.283 |
| C27/write/wavy-5 | Margo | 4.88 | 9.02 | 0.541 |
| C27/write/wavy-5 | brepkit | 1.39 | 9.02 | 0.154 |
| C27/write/wavy-5 | Golf | 1.41 | 9.02 | 0.156 |
| C27/write/wavy-6 | Margo | 4.88 | 9.27 | 0.527 |
| C27/write/wavy-6 | brepkit | 1.37 | 9.27 | 0.148 |
| C27/write/wavy-6 | Golf | 1.67 | 9.27 | 0.180 |

## Download and start

The module and the scripts that start it, in megabytes, as the packages have them. The start is the time until the kernel can be called, with the files on the disk.

| Kernel | Raw | gzip | Brotli | Start, ms |
| --- | ---: | ---: | ---: | ---: |
| Heartwood | 4.32 | 1.64 | 1.21 | 26.0 |
| OCCT 8, occt-wasm | 21.77 | 6.96 | 4.68 | 133 |
| OCCT 7, opencascade.js | 50.71 | 13.92 | 9.63 | 5752 |
| OCCT 8, libcascade | 42.82 | 12.30 | 8.26 | 1455 |
| Margo | 0.54 | 0.16 | 0.13 | 26.4 |
| brepkit | 14.43 | 5.15 | 3.63 | 87.9 |
| solidcore, formcad | 83.30 | 23.60 | 12.52 | 308 |
| Golf | 20.71 | 7.62 | 5.12 | 137 |
| Manifold* | 0.69 | 0.25 | 0.19 | 28.6 |
| JSCAD* | 0.25 | 0.06 | 0.05 | 98.4 |

## Memory of the module

Megabytes that the module holds after it has started, and after a case with all its repeats.

| Kernel | Start | C1 | C4/N32/multi | C9/L3/multi | C15/plate32 | C17/import |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Heartwood | 1.38 | 1.38 | 14.29 | 33.55 | 40.57 | 14.75 |
| OCCT 8, occt-wasm | 134.22 | 134.22 | 134.22 | 193.33 |  | 134.22 |
| OCCT 7, opencascade.js | 104.86 | 104.86 |  |  |  |  |
| OCCT 8, libcascade | 134.22 | 134.22 | 161.09 |  |  | 134.22 |
| Margo | 0.00 |  |  |  |  |  |
| brepkit | 1.51 | 1.57 | 35.85 |  | 44.76 | 24.90 |
| solidcore, formcad | 2.62 | 3.15 |  |  |  |  |
| Golf | 1.70 | 4.98 | 291.77 |  |  | 44.24 |
| Manifold* | 16.78 | 20.19 | 870.25 | 41.94 | – | – |
